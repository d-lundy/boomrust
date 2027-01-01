//! What the command line asks for. The program that is already running gets it as one line.

use std::path::{Path, PathBuf};

use super::{awake::Wish, settings::Switch, shortcut::Then, snap::Place, timer};

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Also records, picks colors and copies text.
    Capture(Then),
    /// Shows the window that gives files new names.
    Rename,
    /// Shows the window that makes a password.
    Password,
    /// Keep the computer awake, or no longer.
    Awake(Wish),
    /// Start a timer, or stop it.
    Timer(timer::Wish),
    /// Edit this picture.
    Edit(PathBuf),
    /// Cut the beginning and the end off this video. Without one, off the last recording.
    Trim(Option<PathBuf>),
    /// Choose a picture to edit.
    Open,
    /// Show what was copied before.
    History,
    /// Show the colors that were picked last.
    Colors,
    /// Show where a window can go.
    Places,
    /// Show what can be done with the copied text.
    Change,
    /// Show which programs have a port open.
    Ports,
    /// Show the window that saves pictures in another format.
    Convert,
    /// Show the window that finds programs.
    Search,
    /// Show the window with saved texts.
    Snippets,
    /// Show what the computer is busy with.
    Monitor,
    /// Starts drawing on the screen, or ends it.
    Draw,
    /// Moves the window in front.
    Snap(Place),
    /// Show the last captures.
    Recent,
    /// Show the main window.
    Home,
    Settings,
    /// Edit the picture on the clipboard. On Linux, not every desktop has a place for the icon and
    /// its menu, so the rest of the menu can be reached like this too.
    #[cfg(target_os = "linux")]
    Clipboard,
    #[cfg(target_os = "linux")]
    Quit,
}

#[cfg(not(target_os = "linux"))]
pub const HELP: &str = "\
boomrust, a small toolbox

boomrust                     start it, or show its window if it runs
boomrust PICTURE             edit a PNG, JPEG or WebP picture
boomrust capture             capture a part of the screen
boomrust capture --copy      ... and copy it at once
boomrust capture --save      ... and save it at once (both work together)
boomrust recent              find a recent capture, if they are kept
boomrust record              record a part of the screen, or stop recording
boomrust trim                cut the beginning and the end off the last recording
boomrust trim VIDEO          ... or off this MP4 video
boomrust color               pick a color from the screen and copy it
boomrust measure             measure something on the screen and copy its size
boomrust text                copy the text or the QR code in a part of the screen
boomrust history             find and copy again what you copied before
boomrust change              change the text that you copied
boomrust colors              show the colors that you picked
boomrust places              show where a window can go
boomrust ports               see which programs have a port open
boomrust convert             save pictures in another format or size
boomrust search              find a program and start it, or calculate
boomrust snippets            copy a text that you saved
boomrust monitor             show what the computer is busy with
boomrust draw                draw on the screen, or stop drawing
boomrust snap left           move the window in front to the left half, also right, top,
                             bottom, top-left ..., full, center and back
boomrust rename              give many files new names
boomrust password            make a password
boomrust awake               keep the computer awake, or stop it
boomrust awake 1h            ... for 1 hour, also 2h, 18:00, on and off
boomrust timer 10m           say when the time is up, also 90s, 1h30m and off
boomrust open                choose a picture to edit
boomrust settings            show Settings
boomrust --version           print the version
boomrust --help              print this
";

#[cfg(target_os = "linux")]
pub const HELP: &str = "\
boomrust, a small toolbox

boomrust                     start it, or show its window if it runs
boomrust PICTURE             edit a PNG, JPEG or WebP picture
boomrust capture             capture a part of the screen
boomrust capture --copy      ... and copy it at once
boomrust capture --save      ... and save it at once (both work together)
boomrust recent              find a recent capture, if they are kept
boomrust record              record a part of the screen, or stop recording
boomrust trim                cut the beginning and the end off the last recording
boomrust trim VIDEO          ... or off this MP4 video
boomrust color               pick a color from the screen and copy it
boomrust measure             measure something on the screen and copy its size
boomrust text                copy the text or the QR code in a part of the screen
boomrust history             find and copy again what you copied before
boomrust change              change the text that you copied
boomrust colors              show the colors that you picked
boomrust places              show where a window can go
boomrust ports               see which programs have a port open
boomrust convert             save pictures in another format or size
boomrust search              find a program and start it, or calculate
boomrust snippets            copy a text that you saved
boomrust monitor             show what the computer is busy with
boomrust draw                draw on the screen, or stop drawing
boomrust snap left           move the window in front to the left half, also right, top,
                             bottom, top-left ..., full, center and back
boomrust rename              give many files new names
boomrust password            make a password
boomrust awake               keep the computer awake, or stop it
boomrust awake 1h            ... for 1 hour, also 2h, 18:00, on and off
boomrust timer 10m           say when the time is up, also 90s, 1h30m and off
boomrust open                choose a picture to edit
boomrust clipboard           edit the picture on the clipboard
boomrust settings            show Settings
boomrust quit                end it
boomrust --version           print the version
boomrust --help              print this
";

/// The notice that the license asks every program with a window or a command line to show.
pub const LEGAL: &str = "\
Copyright (C) 2026 d-lundy. Free software under the GNU General Public License, version 3, without any \
warranty. The license and the source code are at github.com/d-lundy/boomrust.";

/// Reads the arguments after the program's name. Paths start in `folder`.
pub fn parse(arguments: &[String], folder: &Path) -> Result<Request, String> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["open"] => Ok(Request::Open),
        ["history"] => Ok(Request::History),
        ["change"] => Ok(Request::Change),
        ["colors"] => Ok(Request::Colors),
        ["places"] => Ok(Request::Places),
        ["ports"] => Ok(Request::Ports),
        ["rename"] => Ok(Request::Rename),
        ["password"] => Ok(Request::Password),
        ["convert"] => Ok(Request::Convert),
        ["search"] => Ok(Request::Search),
        ["snippets"] => Ok(Request::Snippets),
        ["monitor"] => Ok(Request::Monitor),
        ["draw"] => Ok(Request::Draw),
        ["snap"] => Err("\"snap\" needs a place, for example left.".into()),
        ["snap", place] => Place::from_key(place)
            .map(Request::Snap)
            .ok_or_else(|| format!("\"snap\" does not know {place}.")),
        ["recent"] => Ok(Request::Recent),
        ["settings"] => Ok(Request::Settings),
        ["record"] => Ok(Request::Capture(Then::Record)),
        ["trim"] => Ok(Request::Trim(None)),
        ["trim", path] if !path.is_empty() => Ok(Request::Trim(Some(folder.join(path)))),
        ["color"] => Ok(Request::Capture(Then::Color)),
        ["text"] => Ok(Request::Capture(Then::Text)),
        ["measure"] => Ok(Request::Capture(Then::Measure)),
        ["awake"] => Ok(Request::Awake(Wish::Toggle)),
        ["awake", length] => Wish::from_key(length)
            .map(Request::Awake)
            .ok_or_else(|| format!("\"awake\" does not know {length}.")),
        ["timer"] => Err("\"timer\" needs a time, for example 10m.".into()),
        ["timer", ref time @ ..] => timer::Wish::from_key(&time.join(" "))
            .map(Request::Timer)
            .ok_or_else(|| format!("\"timer\" does not know {}.", time.join(" "))),
        #[cfg(target_os = "linux")]
        ["clipboard"] => Ok(Request::Clipboard),
        #[cfg(target_os = "linux")]
        ["quit"] => Ok(Request::Quit),
        ["capture", ref options @ ..] => {
            let (mut copy, mut save) = (false, false);
            for option in options {
                match *option {
                    "--copy" => copy = true,
                    "--save" => save = true,
                    other => return Err(format!("\"capture\" does not know {other}.")),
                }
            }
            Ok(Request::Capture(match (copy, save) {
                (false, false) => Then::Choose,
                (true, false) => Then::Copy,
                (false, true) => Then::Save,
                (true, true) => Then::Both,
            }))
        }
        // After "--", a name may start with a dash.
        ["--", path] => Ok(Request::Edit(folder.join(path))),
        [path] if !path.starts_with('-') && !path.is_empty() => {
            Ok(Request::Edit(folder.join(path)))
        }
        _ => Err(format!("boomrust does not understand: {}", words.join(" "))),
    }
}

impl Request {
    /// The tool that this belongs to, if it belongs to one.
    pub fn tool(&self) -> Option<Switch> {
        match self {
            Self::Capture(then) => Some(then.tool()),
            Self::Trim(_) => Some(Switch::Recording),
            Self::Rename => Some(Switch::RenameFiles),
            Self::Password => Some(Switch::PasswordMaker),
            Self::Awake(_) => Some(Switch::KeepAwake),
            Self::Timer(_) => Some(Switch::Timer),
            Self::Edit(_) | Self::Open | Self::Recent => Some(Switch::Screenshots),
            #[cfg(target_os = "linux")]
            Self::Clipboard => Some(Switch::Screenshots),
            Self::Colors => Some(Switch::ColorPicker),
            Self::History => Some(Switch::ClipboardHistory),
            Self::Change => Some(Switch::ChangeText),
            Self::Ports => Some(Switch::PortFinder),
            Self::Convert => Some(Switch::ConvertPictures),
            Self::Search => Some(Switch::QuickSearch),
            Self::Snippets => Some(Switch::TextSnippets),
            Self::Monitor => Some(Switch::SystemMonitor),
            Self::Draw => Some(Switch::DrawOnScreen),
            Self::Snap(_) | Self::Places => Some(Switch::SnapWindows),
            Self::Home | Self::Settings => None,
            #[cfg(target_os = "linux")]
            Self::Quit => None,
        }
    }

    pub fn to_line(&self) -> String {
        match self {
            Self::Capture(then) => format!("capture {}", then.key()),
            Self::Awake(wish) => format!("awake {}", wish.key()),
            Self::Timer(wish) => format!("timer {}", wish.key()),
            Self::Edit(path) => {
                format!("edit {}", super::message::escape(&path.to_string_lossy()))
            }
            Self::Trim(None) => "trim".into(),
            Self::Trim(Some(path)) => {
                format!("trim {}", super::message::escape(&path.to_string_lossy()))
            }
            Self::Open => "open".into(),
            Self::History => "history".into(),
            Self::Change => "change".into(),
            Self::Colors => "colors".into(),
            Self::Places => "places".into(),
            Self::Ports => "ports".into(),
            Self::Rename => "rename".into(),
            Self::Password => "password".into(),
            Self::Convert => "convert".into(),
            Self::Search => "search".into(),
            Self::Snippets => "snippets".into(),
            Self::Monitor => "monitor".into(),
            Self::Draw => "draw".into(),
            Self::Snap(place) => format!("snap {}", place.key()),
            Self::Recent => "recent".into(),
            Self::Home => "home".into(),
            Self::Settings => "settings".into(),
            #[cfg(target_os = "linux")]
            Self::Clipboard => "clipboard".into(),
            #[cfg(target_os = "linux")]
            Self::Quit => "quit".into(),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        Some(match line.split_once(' ').unwrap_or((line, "")) {
            ("capture", then) => Self::Capture(Then::from_key(then)?),
            ("awake", wish) => Self::Awake(Wish::from_key(wish)?),
            ("timer", wish) => Self::Timer(timer::Wish::from_key(wish)?),
            ("edit", path) => Self::Edit(full(path)?),
            ("trim", "") => Self::Trim(None),
            ("trim", path) => Self::Trim(Some(full(path)?)),
            ("open", "") => Self::Open,
            ("history", "") => Self::History,
            ("change", "") => Self::Change,
            ("colors", "") => Self::Colors,
            ("places", "") => Self::Places,
            ("ports", "") => Self::Ports,
            ("rename", "") => Self::Rename,
            ("password", "") => Self::Password,
            ("convert", "") => Self::Convert,
            ("search", "") => Self::Search,
            ("snippets", "") => Self::Snippets,
            ("monitor", "") => Self::Monitor,
            ("draw", "") => Self::Draw,
            ("snap", place) => Self::Snap(Place::from_key(place)?),
            ("recent", "") => Self::Recent,
            ("home", "") => Self::Home,
            ("settings", "") => Self::Settings,
            #[cfg(target_os = "linux")]
            ("clipboard", "") => Self::Clipboard,
            #[cfg(target_os = "linux")]
            ("quit", "") => Self::Quit,
            _ => return None,
        })
    }
}

/// The path in a line, which has to be a full one.
fn full(text: &str) -> Option<PathBuf> {
    let path = PathBuf::from(super::message::unescape(text));
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// What comes before the first slash of a full path.
    const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

    fn ask(words: &str) -> Result<Request, String> {
        let words: Vec<_> = words.split(' ').map(str::to_owned).collect();
        parse(&words, Path::new("/here"))
    }

    #[test]
    fn arguments_are_understood() {
        assert_eq!(ask("capture"), Ok(Request::Capture(Then::Choose)));
        assert_eq!(ask("capture --copy"), Ok(Request::Capture(Then::Copy)));
        assert_eq!(
            ask("capture --save --copy"),
            Ok(Request::Capture(Then::Both))
        );
        assert_eq!(ask("record"), Ok(Request::Capture(Then::Record)));
        assert_eq!(ask("awake"), Ok(Request::Awake(Wish::Toggle)));
        assert_eq!(ask("awake off"), Ok(Request::Awake(Wish::Stop)));
        assert_eq!(
            ask("awake 6pm"),
            Ok(Request::from_line("awake 18:00").unwrap())
        );
        assert_eq!(ask("open"), Ok(Request::Open));
        assert_eq!(ask("rename"), Ok(Request::Rename));
        assert_eq!(Request::from_line("rename"), Some(Request::Rename));
        assert_eq!(ask("password"), Ok(Request::Password));
        assert_eq!(Request::from_line("password"), Some(Request::Password));
        assert_eq!(
            ask("timer 10 min"),
            Ok(Request::from_line("timer 10m").unwrap())
        );
        assert_eq!(ask("timer off"), Ok(Request::Timer(timer::Wish::Stop)));
        assert_eq!(ask("recent"), Ok(Request::Recent));
        assert_eq!(Request::from_line("recent"), Some(Request::Recent));
        assert_eq!(ask("settings"), Ok(Request::Settings));
        assert_eq!(ask("draw"), Ok(Request::Draw));
        assert_eq!(Request::from_line("draw"), Some(Request::Draw));
        assert_eq!(ask("a.png"), Ok(Request::Edit("/here/a.png".into())));
        assert_eq!(ask("/b/a.png"), Ok(Request::Edit("/b/a.png".into())));
        assert_eq!(ask("-- -a.png"), Ok(Request::Edit("/here/-a.png".into())));
        for wrong in [
            "--what",
            "a.png b.png",
            "capture --what",
            "record --copy",
            "awake 3h",
            "awake 25:00",
            "awake 1h 2h",
            "timer",
            "timer x",
            "",
        ] {
            assert!(ask(wrong).is_err(), "{wrong}");
        }
    }

    proptest! {
        #[test]
        fn requests_survive(path in "/[^\0]{0,30}", line in any::<String>()) {
            let edit = Request::Edit(format!("{ROOT}{path}").into());
            prop_assert!(!edit.to_line().contains('\n'));
            prop_assert_eq!(Request::from_line(&edit.to_line()), Some(edit));
            for then in Then::ALL.into_iter().chain([Then::Record, Then::Color, Then::Text, Then::Measure]) {
                let capture = Request::Capture(then);
                prop_assert_eq!(Request::from_line(&capture.to_line()), Some(capture));
            }
            for wish in ["1h", "2h", "18:00", "on", "off", "toggle"] {
                let awake = Request::Awake(Wish::from_key(wish).unwrap());
                prop_assert_eq!(Request::from_line(&awake.to_line()), Some(awake));
            }
            if let Some(request) = Request::from_line(&line) {
                prop_assert_eq!(Request::from_line(&request.to_line()), Some(request));
            }
        }
    }
}
