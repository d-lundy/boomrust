//! `boomrust --pin`: a picture that stays on top of all windows.
//!
//! Each one is a process of its own, which gets the picture from the tray process and tells it
//! what the user wants.

use std::{
    io::{BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    thread,
};

use super::{
    canvas::{Canvas, Frame, Layer, Shape},
    events::on_main_thread,
    select::{parse_place, place_text},
    system,
    x11::pin as x11,
};
use crate::{
    core::{
        files,
        geometry::Area,
        message::{self, read_line},
        picture::Picture,
        selection::PointRect,
    },
    ui::icons,
};

/// No side gets shorter than this, so the picture can always be found and moved.
const LEAST: f64 = 48.0;
/// How many times its own size a picture can have.
const MOST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Copy,
    Save,
    Edit,
    Close,
}

const WISHES: [(Wish, &str); 3] = [
    (Wish::Copy, "copy"),
    (Wish::Save, "save"),
    (Wish::Edit, "edit"),
];

/// A place in the middle of the screen for a picture, which is made smaller if it has to.
pub fn in_middle(screen: PointRect, (width, height): (u32, u32)) -> PointRect {
    const ROOM: f64 = 0.7;
    let (width, height) = (f64::from(width), f64::from(height));
    let shrink = (screen.width * ROOM / width)
        .min(screen.height * ROOM / height)
        .min(1.0);
    let (width, height) = ((width * shrink).max(1.0), (height * shrink).max(1.0));
    PointRect {
        x: (screen.x + (screen.width - width) / 2.0).round(),
        y: (screen.y + (screen.height - height) / 2.0).round(),
        width,
        height,
    }
}

/// The frame made larger or smaller around `at`, which is a part of its size.
fn resized(
    frame: PointRect,
    natural: (f64, f64),
    least: f64,
    factor: f64,
    at: (f64, f64),
) -> PointRect {
    let least = least / natural.0.min(natural.1).max(1.0);
    let now = frame.width / natural.0.max(1.0);
    // A picture that is small already may stay as it is.
    let scale = (now * factor).clamp(least.min(1.0), MOST);
    let (width, height) = (natural.0 * scale, natural.1 * scale);
    PointRect {
        x: frame.x + (frame.width - width) * at.0,
        y: frame.y + (frame.height - height) * at.1,
        width,
        height,
    }
}

/// What a pinned picture looks like and does, on X11 and Wayland alike.
pub struct View {
    picture: Picture,
    shown: Canvas,
    /// The picture in the size of the window, if that is another one.
    scaled: Option<Canvas>,
    pub frame: PointRect,
    natural: (f64, f64),
    pub scale: f64,
    /// Whether the pointer is over it, and over its button.
    pub hover: (bool, bool),
}

impl View {
    pub fn new(picture: Picture, frame: PointRect, scale: f64) -> Self {
        Self {
            shown: Canvas::of(&picture),
            picture,
            scaled: None,
            frame,
            natural: (frame.width, frame.height),
            scale,
            hover: (false, false),
        }
    }

    /// The place in whole pixels: left, top, width and height.
    pub fn whole(&self) -> (i32, i32, u32, u32) {
        let side = |side: f64| side.round().max(1.0) as u32;
        let PointRect {
            x,
            y,
            width,
            height,
        } = self.frame;
        (
            x.round() as i32,
            y.round() as i32,
            side(width),
            side(height),
        )
    }

    /// In the top right corner.
    pub fn close_button(&self) -> Area {
        let (gap, side) = ((6.0 * self.scale) as i32, (28.0 * self.scale) as i32);
        let right = self.whole().2 as i32 - gap;
        Area::new(right - side, gap, right, gap + side)
    }

    /// Returns whether it looks different now.
    pub fn point_at(&mut self, at: Option<(i32, i32)>) -> bool {
        let button = self.close_button();
        let is_on = at.is_some_and(|(x, y)| {
            (button.left..button.right).contains(&x) && (button.top..button.bottom).contains(&y)
        });
        let hover = (at.is_some(), is_on);
        std::mem::replace(&mut self.hover, hover) != hover
    }

    /// Keeps the point under the pointer where it is.
    pub fn resize(&mut self, steps: f64, (x, y): (i32, i32)) {
        let part = |at: i32, side: f64| (f64::from(at) / side.max(1.0)).clamp(0.0, 1.0);
        let at = (part(x, self.frame.width), part(y, self.frame.height));
        let least = LEAST * self.scale;
        let factor = (steps / 10.0).exp();
        self.frame = resized(self.frame, self.natural, least, factor, at);
    }

    pub fn actual_size(&mut self) {
        let back = self.natural.0 / self.frame.width;
        let least = LEAST * self.scale;
        self.frame = resized(self.frame, self.natural, least, back, (0.5, 0.5));
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let size = (frame.width as u32, frame.height as u32);
        let area = frame.area();
        if self.shown.size() == size {
            self.scaled = None;
            frame.copy(&self.shown, area);
        } else {
            if self.scaled.as_ref().is_none_or(|old| old.size() != size) {
                self.scaled = self.shown.scaled(size);
            }
            if let Some(scaled) = &self.scaled {
                frame.copy(scaled, area);
            }
        }
        // Else a white picture would have no edge on a white page.
        frame.border(area, 1, [128; 3], area);
        if self.hover.0 {
            self.draw_close(frame);
        }
    }

    fn draw_close(&self, frame: &mut Frame) {
        let button = self.close_button();
        let color = if self.hover.1 {
            [0xc6, 0x28, 0x28]
        } else {
            [0x2a, 0x2a, 0x30]
        };
        let look = Shape {
            corner: (8.0 * self.scale) as f32,
            fill: (color, 0.95),
            line: None,
        };
        let all = frame.area();
        if let Some(shape) = Layer::shape(button.width(), button.height(), look) {
            frame.lay_over(&shape, (button.left, button.top), all);
        }
        let side = (16.0 * self.scale) as i32;
        if let Some(icon) = Layer::icon(icons::CLOSE, side as u32, [255; 3]) {
            let gap = (button.width() as i32 - side) / 2;
            frame.lay_over(&icon, (button.left + gap, button.top + gap), all);
        }
    }

    /// Tells the tray process, which needs the picture for it.
    pub fn send(&self, wish: Wish) {
        let Some((_, name)) = WISHES.iter().find(|(known, _)| *known == wish) else {
            return;
        };
        let mut out = std::io::stdout().lock();
        let _ =
            writeln!(out, "{name}").and_then(|()| message::write_picture(&mut out, &self.picture));
    }
}

/// Runs `boomrust --pin [place]`, with the picture on its input.
pub fn run(place: Option<&str>) -> bool {
    let place = place.and_then(parse_place);
    let mut input = BufReader::new(std::io::stdin());
    let Ok(Some(picture)) = message::read_picture(&mut input) else {
        return false;
    };
    // The tray closes the pipe when the picture should go away.
    thread::spawn(move || {
        let _ = read_line(&mut input);
        std::process::exit(0);
    });
    let result = x11::show(picture, place);
    if let Err(reason) = &result {
        eprintln!("{reason}");
    }
    result.is_ok()
}

// The tray's side of it

/// Disappears when dropped.
pub struct Pin {
    pub number: u32,
    _input: ChildStdin,
}

/// Called on the main thread with the number of the pin and, if there is a wish for it, the
/// picture.
type Done = fn(u32, Wish, Option<Picture>);

impl Pin {
    /// Without a place, it is in the middle of the screen.
    pub fn new(
        number: u32,
        picture: Picture,
        place: Option<(PointRect, f64)>,
        done: Done,
    ) -> Result<Self, String> {
        let failed = |error: std::io::Error| files::reason(&error);
        let mut child = Command::new(system::PROGRAM)
            .arg("--pin")
            .args(place.map(|(place, scale)| place_text(place, scale)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let mut input = child.stdin.take().ok_or("The picture could not be sent.")?;
        message::write_picture(&mut input, &picture).map_err(failed)?;
        thread::spawn(move || listen(number, child, done));
        Ok(Self {
            number,
            _input: input,
        })
    }
}

fn listen(number: u32, mut child: Child, done: Done) {
    if let Some(output) = child.stdout.take() {
        let mut output = BufReader::new(output);
        while let Some(line) = read_line(&mut output) {
            let wish = WISHES.iter().find(|(_, name)| *name == line);
            let (Some((wish, _)), Ok(Some(picture))) = (wish, message::read_picture(&mut output))
            else {
                break;
            };
            on_main_thread(move || done(number, *wish, Some(picture)));
        }
    }
    let _ = child.wait();
    on_main_thread(move || done(number, Wish::Close, None));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PointRect {
        PointRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_pin_starts_in_the_middle_and_fits() {
        let screen = rect(-1000.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            in_middle(screen, (200, 100)),
            rect(-600.0, 350.0, 200.0, 100.0)
        );
        let large = in_middle(screen, (10_000, 100));
        assert!((large.width - 700.0).abs() < 0.01 && (large.height - 7.0).abs() < 0.01);
    }

    #[test]
    fn resizing_keeps_the_shape_the_point_and_the_limits() {
        let start = rect(100.0, 100.0, 200.0, 100.0);
        let natural = (200.0, 100.0);
        let larger = resized(start, natural, LEAST, 2.0, (0.5, 0.0));
        assert_eq!(larger, rect(0.0, 100.0, 400.0, 200.0));
        let most = resized(start, natural, LEAST, 99.0, (0.0, 0.0));
        assert_eq!(most.width, 800.0);
        let least = resized(start, natural, LEAST, 0.001, (0.0, 0.0));
        assert_eq!((least.width, least.height), (96.0, 48.0));
        // Already below the limit: it does not jump.
        let small = rect(0.0, 0.0, 20.0, 10.0);
        assert_eq!(resized(small, (20.0, 10.0), LEAST, 0.5, (0.0, 0.0)), small);
    }
}
