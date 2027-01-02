//! `boomrust --select`: freezes the screen and lets the user choose a part of it.
//!
//! It is a process of its own, so that everything a capture needs is gone afterwards. It tells the
//! tray process what the user wants, one line at a time, followed by the picture.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    thread,
};

use super::{
    capture::Shot,
    capture_screen::{CaptureScreen, Options, Outcome},
    events::on_main_thread,
    recorder::Order,
    system, timing,
    wayland::{self, Wayland},
    x11::{self, X11},
};
use crate::core::{
    card::Near,
    document::Color,
    files,
    last_areas::LastAreas,
    message::{self, read_line},
    picture::Picture,
    ruler::size_text,
    selection::{PixelRect, PointRect},
    settings::{self, Change, Settings, color_text},
    shortcut::Then,
};

/// What covers the displays while the user selects.
pub trait Stage {
    fn open(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String>;
    /// Waits for something to happen, passes it on, and shows what has changed.
    fn next(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String>;
    /// It can open again after this.
    fn close(&mut self);
}

/// What the tray process has to do with a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Copy,
    Save,
    Both,
    Edit,
    Pin,
    Text,
}

/// From the capture screen to the tray.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// It covers the displays now.
    Open,
    /// Something is selected, so an editor may be needed soon.
    Selected,
    SettingsChanged,
    /// Where the thing is that comes next.
    Near(Near),
    Color(Color),
    /// What the ruler found, as it is copied.
    Measured(String),
    Record(Order),
    Scroll(Order),
    /// A picture follows. This is its place on the desktop, and the scale there.
    Wish(Wish, PointRect, f64),
    Failed(String),
}

const WISHES: [(Wish, &str); 6] = [
    (Wish::Copy, "copy"),
    (Wish::Save, "save"),
    (Wish::Both, "both"),
    (Wish::Edit, "edit"),
    (Wish::Pin, "pin"),
    (Wish::Text, "text"),
];
const AGAIN: &str = "again";

/// A place and a scale, as they are written between processes.
pub fn place_text(at: PointRect, scale: f64) -> String {
    let PointRect {
        x,
        y,
        width,
        height,
    } = at;
    format!("{x} {y} {width} {height} {scale}")
}

pub fn parse_place(text: &str) -> Option<(PointRect, f64)> {
    let numbers: Option<Vec<f64>> = text
        .split(' ')
        .map(|number| number.parse().ok().filter(|n: &f64| n.is_finite()))
        .collect();
    let &[x, y, width, height, scale] = numbers?.as_slice() else {
        return None;
    };
    let area = PointRect {
        x,
        y,
        width,
        height,
    };
    (width > 0.0 && height > 0.0 && scale > 0.0).then_some((area, scale))
}

impl News {
    pub fn to_line(&self) -> String {
        match self {
            Self::Open => "open".into(),
            Self::Selected => "selected".into(),
            Self::SettingsChanged => "settings-changed".into(),
            Self::Near(near) => format!("near {}", near.to_words()),
            Self::Color(color) => format!("color {}", color_text(*color)),
            Self::Measured(size) => format!("measured {size}"),
            Self::Wish(wish, place, scale) => {
                let name = WISHES.iter().find(|(known, _)| known == wish);
                let name = name.map_or("", |(_, name)| name);
                format!("{name} {}", place_text(*place, *scale))
            }
            Self::Record(order) => format!("record {}", order.to_line()),
            Self::Scroll(order) => format!("scroll {}", order.to_line()),
            // All reasons are boomrust's own and have one line.
            Self::Failed(reason) => format!("failed {}", reason.replace('\n', " ")),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        Some(match line.split_once(' ').unwrap_or((line, "")) {
            ("open", "") => Self::Open,
            ("selected", "") => Self::Selected,
            ("settings-changed", "") => Self::SettingsChanged,
            ("near", near) => Self::Near(Near::from_words(near.split(' '))?),
            ("color", color) => Self::Color(settings::color(color)?),
            ("measured", size) if !size.is_empty() => Self::Measured(size.into()),
            ("failed", reason) => Self::Failed(reason.into()),
            ("record", order) => Self::Record(Order::from_line(order)?),
            ("scroll", order) => Self::Scroll(Order::from_line(order)?),
            (name, place) => {
                let (wish, _) = WISHES.iter().find(|(_, known)| *known == name)?;
                let (place, scale) = parse_place(place)?;
                Self::Wish(*wish, place, scale)
            }
        })
    }
}

// The process of the capture screen

fn say(news: &News) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", news.to_line()).and_then(|()| out.flush());
}

/// Runs `boomrust --select <then>`.
pub fn run(then: &str) {
    let then = Then::from_key(then).unwrap_or_default();
    if let Err(reason) = select(then) {
        say(&News::Failed(reason));
    }
}

fn select(then: Then) -> Result<(), String> {
    timing::mark("select started");
    // The tray reports problems with this file.
    let settings = system::settings_file().load().settings;
    let (shots, mut stage) = freeze(settings.pointer && !then.only_reads())?;
    timing::mark("captured");
    let last = std::fs::read_to_string(system::last_areas_file());
    let mut last = LastAreas::parse(&last.unwrap_or_default());
    let mut screens: Vec<_> = shots
        .into_iter()
        .map(|shot| {
            let area = last.get(&name_of(&shot));
            let options = options(&settings, then, area, &shot);
            CaptureScreen::new(shot, options)
        })
        .collect();
    loop {
        stage.open(&mut screens)?;
        timing::mark("window sent");
        say(&News::Open);
        let (at, outcome) = decide(&mut *stage, &mut screens)?;
        stage.close();
        timing::mark("closed");
        let shot = screens[at].shot();
        let (wish, area) = match outcome {
            Outcome::Color(color) => {
                let at = screens[at].pointed().unwrap_or_default();
                say(&News::Near(shot.near(at)));
                say(&News::Color(color));
                return Ok(());
            }
            Outcome::Measure(area) => {
                let scale = settings.ruler_scale(shot.display.scale);
                say(&News::Near(shot.near(area)));
                say(&News::Measured(size_text(area, scale)));
                return Ok(());
            }
            Outcome::Copy(area) => (Wish::Copy, area),
            Outcome::Save(area) => (Wish::Save, area),
            Outcome::CopyAndSave(area) => (Wish::Both, area),
            Outcome::Edit(area) => (Wish::Edit, area),
            Outcome::Pin(area) => (Wish::Pin, area),
            Outcome::Text(area) => {
                say(&News::Near(shot.near(area)));
                (Wish::Text, area)
            }
            Outcome::Record(area) | Outcome::Scroll(area) => {
                say(&News::Near(shot.near(area)));
                let place = shot.display.area;
                let order = Order {
                    display: name_of(shot),
                    place: (place.x, place.y),
                    is_only: screens.len() == 1,
                    shown: shot.pixels(),
                    area,
                };
                say(&match outcome {
                    Outcome::Scroll(_) => News::Scroll(order),
                    _ => News::Record(order),
                });
                remember(&mut last, &name_of(shot), area);
                return Ok(());
            }
            Outcome::Cancel | Outcome::Selected | Outcome::Switched(..) => return Ok(()),
        };
        send(shot, wish, area)?;
        remember(&mut last, &name_of(shot), area);
        // Until the tray is done with it, this moment can come back.
        if read_line(&mut std::io::stdin().lock()).as_deref() != Some(AGAIN) {
            return Ok(());
        }
    }
}

fn remember(last: &mut LastAreas, name: &str, area: PixelRect) {
    if last.get(name) != Some(area) {
        last.set(name, area);
        // Forgetting an area is no reason for a message.
        let _ = files::replace(&system::last_areas_file(), last.to_text().as_bytes());
    }
}

/// Reads the screen, and prepares what will cover it.
fn freeze(with_pointer: bool) -> Result<(Vec<Shot>, Box<dyn Stage>), String> {
    if system::has_wayland() {
        let mut wayland = Wayland::connect()?;
        timing::mark("on Wayland");
        let shots = wayland::shots(&mut wayland, with_pointer)?;
        return Ok((shots, Box::new(wayland::Cover::new(wayland))));
    }
    let x11 = X11::connect()?;
    let shot = x11.capture(with_pointer)?;
    Ok((vec![shot], Box::new(x11::Cover::new(x11)?)))
}

/// Names in the file have no spaces.
fn name_of(shot: &Shot) -> String {
    shot.display.name.replace(char::is_whitespace, "-")
}

fn options(settings: &Settings, then: Then, last: Option<PixelRect>, shot: &Shot) -> Options {
    Options {
        highlight_windows: settings.highlight_windows,
        magnifier: settings.magnifier,
        icon_buttons: settings.icon_buttons,
        can_record: settings.recording,
        can_scroll: settings.scrolling,
        then,
        colors: settings.copies_colors_as(),
        ruler_scale: settings.ruler_scale(shot.display.scale),
        // The display may have another size now.
        last: last.filter(|area| area.is_inside(shot.pixels())),
    }
}

/// Waits until the user has decided. Returns on which display, too.
fn decide(
    stage: &mut dyn Stage,
    screens: &mut [CaptureScreen],
) -> Result<(usize, Outcome), String> {
    loop {
        for (at, screen) in screens.iter_mut().enumerate() {
            for outcome in screen.outcomes() {
                match outcome {
                    Outcome::Selected => say(&News::Selected),
                    Outcome::Switched(switch, on) => {
                        let change = Change::Switch(switch, on);
                        // It still counts for this capture.
                        if system::settings_file().save(&change).is_ok() {
                            say(&News::SettingsChanged);
                        }
                    }
                    outcome => return Ok((at, outcome)),
                }
            }
        }
        stage.next(screens)?;
    }
}

fn send(shot: &Shot, wish: Wish, area: PixelRect) -> Result<(), String> {
    let picture = shot.part(area)?;
    let mut out = std::io::stdout().lock();
    let news = News::Wish(wish, shot.place_of(area), shot.display.scale);
    writeln!(out, "{}", news.to_line())
        .and_then(|()| message::write_picture(&mut out, &picture))
        .map_err(|error| files::reason(&error))
}

// The tray's side of it

/// A running capture. Dropping it ends it.
pub struct Selecting {
    input: Option<ChildStdin>,
}

/// What the tray does with news. All of it runs on the main thread.
#[derive(Clone, Copy)]
pub struct Handler {
    pub news: fn(News, Option<Picture>),
    /// The process ended. `false` means that it crashed.
    pub closed: fn(bool),
}

impl Selecting {
    pub fn start(then: Then, token: Option<String>, handler: Handler) -> Result<Self, String> {
        let mut child = Command::new(system::PROGRAM)
            .args(["--select", then.key()])
            .envs(token.map(|token| ("XDG_ACTIVATION_TOKEN", token)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| files::reason(&error))?;
        let input = child.stdin.take();
        thread::spawn(move || listen(child, handler));
        Ok(Self { input })
    }

    /// Goes back to the selection.
    pub fn show_again(&mut self) {
        if let Some(input) = &mut self.input {
            let _ = writeln!(input, "{AGAIN}");
        }
    }
}

fn listen(mut child: Child, handler: Handler) {
    if let Some(output) = child.stdout.take() {
        read_news(&mut BufReader::new(output), handler);
    }
    let well = child.wait().is_ok_and(|status| status.success());
    on_main_thread(move || (handler.closed)(well));
}

fn read_news(output: &mut impl BufRead, handler: Handler) {
    while let Some(line) = read_line(output) {
        let Some(news) = News::from_line(&line) else {
            continue;
        };
        let picture = match news {
            News::Wish(..) => match message::read_picture(output) {
                Ok(Some(picture)) => Some(picture),
                // The next lines would be pixels.
                _ => return,
            },
            _ => None,
        };
        on_main_thread(move || (handler.news)(news, picture));
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn news_survive(
            place in any::<(i16, i16, u16, u16, u8)>(),
            at in 0..WISHES.len(),
            line in ".{0,40}",
        ) {
            let (x, y, width, height, scale) = place;
            let place = PointRect {
                x: f64::from(x) / 3.0,
                y: y.into(),
                width: f64::from(width) + 0.25,
                height: f64::from(height) + 1.0,
            };
            let wish = News::Wish(WISHES[at].0, place, f64::from(scale) / 4.0 + 1.0);
            prop_assert_eq!(News::from_line(&wish.to_line()), Some(wish));
            let _ = News::from_line(&line);
        }
    }

    #[test]
    fn short_news_survive_and_wrong_ones_are_ignored() {
        for news in [
            News::Open,
            News::Selected,
            News::SettingsChanged,
            News::Color([1, 2, 255]),
            News::Measured("12 × 34.5".into()),
            News::Failed("No screen.".into()),
        ] {
            assert_eq!(News::from_line(&news.to_line()), Some(news));
        }
        for wrong in [
            "",
            "copy",
            "copy 1 2 3 4",
            "copy 1 2 0 4 1",
            "copy 1 2 NaN 4 1",
        ] {
            assert_eq!(News::from_line(wrong), None, "{wrong}");
        }
    }
}
