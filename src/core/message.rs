//! What the menu bar process and a window process say to each other.
//!
//! Each message is one line of text on a pipe. The editor's picture goes the same way, as
//! a line with its size followed by its pixels.

use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};

use super::{
    awake::Awake,
    card::Card,
    color,
    document::Color,
    history::{self, Entry, Source},
    picture::{Picture, byte_size},
    request::Request,
    shortcut::{Purpose, Shortcut},
    timer::Timer,
    update::{Stage, Wish},
    vault::Key,
};

/// From a window to the menu bar.
#[derive(Clone, Debug, PartialEq)]
pub enum FromWindow {
    /// A picture was saved here.
    Saved(PathBuf),
    /// The user saved a part of a video here, as a video or as a GIF.
    Trimmed(PathBuf),
    /// Leave this file out of the list of saved ones, or all of them.
    Forget(Option<PathBuf>),
    /// A picture was copied here.
    Copied,
    /// Keep the picture that follows on top of all windows.
    Pin,
    /// A setting changed that the menu bar has to act on.
    SettingsChanged,
    /// The user is about to press new keys, so let them through.
    PauseShortcut,
    /// Try this shortcut, and report when it is pressed.
    TryShortcut(Purpose, Shortcut),
    /// The pressed shortcut is the one to use from now on.
    KeepShortcut,
    DropShortcut(Purpose),
    /// Go back to the shortcut from before.
    ResumeShortcut,
    /// Start again, so that a new permission takes effect.
    Restart,
    /// Do this about a newer version.
    Update(Wish),
    History(Source, Act),
    /// Start a tool, as soon as this window is gone. The main window comes back afterwards.
    Do(Request),
    /// Start a tool that is not in the way of this window.
    Now(Request),
    /// Show the settings with the page of the tools.
    Tools,
    /// Start the recording that was asked about.
    Record,
    Quit,
}

/// What the user does with the clipboard history. The number is the one of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pin(u64),
    Unpin(u64),
    Remove(u64),
    /// Opens its picture in the editor.
    Edit(u64),
    /// Everything that is not pinned.
    Clear,
}

impl Act {
    fn to_words(self) -> String {
        match self {
            Self::Pin(id) => format!("pin {id}"),
            Self::Unpin(id) => format!("unpin {id}"),
            Self::Remove(id) => format!("remove {id}"),
            Self::Edit(id) => format!("edit {id}"),
            Self::Clear => "clear".into(),
        }
    }

    fn from_words(words: &str) -> Option<Self> {
        Some(match split(words) {
            ("pin", id) => Self::Pin(id.parse().ok()?),
            ("unpin", id) => Self::Unpin(id.parse().ok()?),
            ("remove", id) => Self::Remove(id.parse().ok()?),
            ("edit", id) => Self::Edit(id.parse().ok()?),
            ("clear", "") => Self::Clear,
            _ => return None,
        })
    }
}

/// From the menu bar to a window.
#[derive(Clone, Debug, PartialEq)]
pub enum ToWindow {
    ShortcutReady,
    ShortcutRefused(String),
    ShortcutArrived,
    /// boomrust has just started and could not use a shortcut.
    ShortcutFailed(Purpose, String),
    /// The desktop keeps this shortcut, and calls its keys like this. `None` if there are none.
    ShortcutIs(Purpose, Option<String>),
    /// Settings were changed in the menu.
    SettingsChanged,
    /// What is known about a newer version.
    Update(Stage),
    /// Edit the picture in this file.
    Open(PathBuf),
    /// The user wants to see this window again.
    ComeForward,
    /// The same, with the page of the tools.
    ShowTools,
    /// The main window shows where this is done.
    Show(Request),
    /// After this line come the key and the list, see `history`.
    History(Source),
    /// The tool of this window was turned off.
    Close,
    /// Go away for a moment, because something else needs the keyboard, and come back.
    Rest,
    Resume,
    /// The list of saved files is another one now.
    Captures,
    /// Keep Awake or the timer has started or ended.
    Running(Running),
    /// The colors that were picked last, the newest first.
    Colors(Vec<Color>),
    /// What the card shows.
    Card(Card),
    /// For how many seconds a recording runs.
    Recorded(u64),
    /// Why something could not be done with an entry.
    HistoryRefused(String),
}

/// What runs in the menu bar process until its time is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running {
    pub awake: Option<Awake>,
    pub timer: Option<Timer>,
}

impl Running {
    fn to_words(self) -> String {
        let none = || "-".into();
        let awake = self.awake.map_or_else(none, Awake::to_word);
        let timer = self.timer.map_or_else(none, Timer::to_word);
        format!("{awake} {timer}")
    }

    fn from_words(words: &str) -> Option<Self> {
        let (awake, timer) = split(words);
        Some(Self {
            awake: match awake {
                "-" => None,
                word => Some(Awake::from_word(word)?),
            },
            timer: match timer {
                "-" => None,
                word => Some(Timer::from_word(word)?),
            },
        })
    }
}

const LONGEST_LINE: u64 = 16 * 1024;

pub(super) fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub(super) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        out.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            },
            other => other,
        });
    }
    out
}

fn split(line: &str) -> (&str, &str) {
    line.split_once(' ').unwrap_or((line, ""))
}

impl FromWindow {
    pub fn to_line(&self) -> String {
        match self {
            // A path that is not valid text only loses the "show last saved file" shortcut.
            Self::Saved(path) => format!("saved {}", escape(&path.to_string_lossy())),
            Self::Trimmed(path) => format!("trimmed {}", escape(&path.to_string_lossy())),
            Self::PauseShortcut => "pause-shortcut".into(),
            Self::Copied => "copied".into(),
            Self::Pin => "pin".into(),
            Self::SettingsChanged => "settings-changed".into(),
            Self::TryShortcut(purpose, shortcut) => {
                format!("try-shortcut {} {shortcut}", purpose.key())
            }
            Self::DropShortcut(purpose) => format!("drop-shortcut {}", purpose.key()),
            Self::KeepShortcut => "keep-shortcut".into(),
            Self::ResumeShortcut => "resume-shortcut".into(),
            Self::Restart => "restart".into(),
            Self::Update(wish) => format!("update {}", wish.key()),
            Self::History(source, act) => format!("history {} {}", source.window(), act.to_words()),
            Self::Do(request) => format!("do {}", request.to_line()),
            Self::Tools => "tools".into(),
            Self::Record => "record".into(),
            Self::Quit => "quit".into(),
            Self::Forget(None) => "forget".into(),
            Self::Forget(Some(path)) => format!("forget {}", escape(&path.to_string_lossy())),
            Self::Now(request) => format!("now {}", request.to_line()),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        Some(match split(line) {
            ("saved", path) if !path.is_empty() => Self::Saved(unescape(path).into()),
            ("trimmed", path) if !path.is_empty() => Self::Trimmed(unescape(path).into()),
            ("pause-shortcut", "") => Self::PauseShortcut,
            ("copied", "") => Self::Copied,
            ("pin", "") => Self::Pin,
            ("settings-changed", "") => Self::SettingsChanged,
            ("try-shortcut", rest) => {
                let (purpose, shortcut) = split(rest);
                Self::TryShortcut(Purpose::from_key(purpose)?, shortcut.parse().ok()?)
            }
            ("drop-shortcut", purpose) => Self::DropShortcut(Purpose::from_key(purpose)?),
            ("keep-shortcut", "") => Self::KeepShortcut,
            ("resume-shortcut", "") => Self::ResumeShortcut,
            ("restart", "") => Self::Restart,
            ("update", wish) => Self::Update(Wish::from_key(wish)?),
            ("history", rest) => {
                let (source, act) = split(rest);
                Self::History(Source::of_window(source)?, Act::from_words(act)?)
            }
            ("do", request) => Self::Do(Request::from_line(request)?),
            ("tools", "") => Self::Tools,
            ("record", "") => Self::Record,
            ("quit", "") => Self::Quit,
            ("forget", "") => Self::Forget(None),
            ("forget", path) => Self::Forget(Some(unescape(path).into())),
            ("now", request) => Self::Now(Request::from_line(request)?),
            _ => return None,
        })
    }
}

impl ToWindow {
    pub fn to_line(&self) -> String {
        match self {
            Self::ShortcutReady => "shortcut-ready".into(),
            Self::ShortcutRefused(reason) => format!("shortcut-refused {}", escape(reason)),
            Self::ShortcutArrived => "shortcut-arrived".into(),
            Self::ShortcutIs(purpose, keys) => {
                let keys = keys.as_deref().unwrap_or_default();
                format!("shortcut-is {} {}", purpose.key(), escape(keys))
            }
            Self::SettingsChanged => "settings-changed".into(),
            Self::Update(stage) => format!("update {}", escape(&stage.to_line())),
            Self::Open(path) => format!("open {}", escape(&path.to_string_lossy())),
            Self::ComeForward => "come-forward".into(),
            Self::ShowTools => "show-tools".into(),
            Self::Show(request) => format!("show {}", request.to_line()),
            Self::History(source) => format!("history {}", source.window()),
            Self::Close => "close".into(),
            Self::Captures => "captures".into(),
            Self::Running(running) => format!("running {}", running.to_words()),
            Self::Colors(all) => format!("colors {}", color::to_words(all)),
            Self::Card(card) => format!("card {}", card.to_words()),
            Self::Recorded(seconds) => format!("recorded {seconds}"),
            Self::Rest => "rest".into(),
            Self::Resume => "resume".into(),
            Self::HistoryRefused(reason) => format!("history-refused {}", escape(reason)),
            Self::ShortcutFailed(purpose, reason) => {
                format!("shortcut-failed {} {}", purpose.key(), escape(reason))
            }
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        Some(match split(line) {
            ("shortcut-ready", "") => Self::ShortcutReady,
            ("shortcut-refused", reason) => Self::ShortcutRefused(unescape(reason)),
            ("shortcut-arrived", "") => Self::ShortcutArrived,
            ("shortcut-is", rest) => {
                let (purpose, keys) = split(rest);
                let keys = Some(unescape(keys)).filter(|keys| !keys.is_empty());
                Self::ShortcutIs(Purpose::from_key(purpose)?, keys)
            }
            ("settings-changed", "") => Self::SettingsChanged,
            ("update", stage) => Self::Update(Stage::from_line(&unescape(stage))?),
            ("open", path) if !path.is_empty() => Self::Open(unescape(path).into()),
            ("come-forward", "") => Self::ComeForward,
            ("show-tools", "") => Self::ShowTools,
            ("show", request) => Self::Show(Request::from_line(request)?),
            ("history", source) => Self::History(Source::of_window(source)?),
            ("close", "") => Self::Close,
            ("captures", "") => Self::Captures,
            ("running", words) => Self::Running(Running::from_words(words)?),
            ("colors", words) => Self::Colors(color::from_words(words)?),
            ("card", words) => Self::Card(Card::from_words(words)?),
            ("recorded", seconds) => Self::Recorded(seconds.parse().ok()?),
            ("rest", "") => Self::Rest,
            ("resume", "") => Self::Resume,
            ("history-refused", reason) => Self::HistoryRefused(unescape(reason)),
            ("shortcut-failed", rest) => {
                let (purpose, reason) = split(rest);
                Self::ShortcutFailed(Purpose::from_key(purpose)?, unescape(reason))
            }
            _ => return None,
        })
    }
}

/// Reads one line without its line break. `None` at the end or when a line is too long.
pub fn read_line(from: &mut impl BufRead) -> Option<String> {
    let mut line = String::new();
    from.by_ref()
        .take(LONGEST_LINE)
        .read_line(&mut line)
        .ok()
        .filter(|_| line.ends_with('\n'))?;
    line.pop();
    Some(line)
}

/// The key of the pictures, and all entries.
pub type History = (Key, Vec<Entry>);

/// `ToWindow::History` with all that belongs to it.
pub fn write_history(
    to: &mut impl Write,
    source: Source,
    key: &Key,
    entries: &[Entry],
) -> io::Result<()> {
    writeln!(to, "{}", ToWindow::History(source).to_line())?;
    to.write_all(key.bytes())?;
    history::write(to, entries)
}

/// What follows after that line. `None` if it is broken.
pub fn read_history(from: &mut impl Read) -> Option<History> {
    Some((Key::read(from)?, history::read(from)?))
}

pub fn write_picture(to: &mut impl Write, picture: &Picture) -> io::Result<()> {
    let (width, height) = picture.size();
    writeln!(to, "picture {width} {height}")?;
    to.write_all(picture.rgba())?;
    to.flush()
}

/// Returns `None` if the other side closed the pipe without sending anything.
pub fn read_picture(from: &mut impl BufRead) -> Result<Option<Picture>, String> {
    let broken = || "The picture did not arrive.".to_string();
    if from
        .fill_buf()
        .map_err(|error| super::files::reason(&error))?
        .is_empty()
    {
        return Ok(None);
    }
    let line = read_line(from).ok_or_else(broken)?;
    let numbers = line.strip_prefix("picture ").ok_or_else(broken)?;
    let (width, height) = split(numbers);
    let width = width.parse().map_err(|_| broken())?;
    let height = height.parse().map_err(|_| broken())?;
    let size = byte_size(width, height)?;
    // Grow with what arrives, so a false size cannot claim memory.
    let mut rgba = Vec::new();
    from.take(size as u64)
        .read_to_end(&mut rgba)
        .map_err(|error| super::files::reason(&error))?;
    Picture::new(width, height, rgba).map(Some)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn paths_and_reasons_survive(text in "[^\0]{1,40}") {
            let trimmed = FromWindow::Trimmed(text.clone().into());
            prop_assert_eq!(FromWindow::from_line(&trimmed.to_line()), Some(trimmed));
            let saved = FromWindow::Saved(text.clone().into());
            let line = saved.to_line();
            prop_assert!(!line.contains('\n'));
            prop_assert_eq!(FromWindow::from_line(&line), Some(saved));
            let failed = ToWindow::ShortcutFailed(Purpose::Copy, text.clone());
            prop_assert_eq!(ToWindow::from_line(&failed.to_line()), Some(failed));
            let refused = ToWindow::ShortcutRefused(text);
            prop_assert_eq!(ToWindow::from_line(&refused.to_line()), Some(refused));
        }

        #[test]
        fn broken_input_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
            let _ = read_picture(&mut bytes.as_slice());
            let text = String::from_utf8_lossy(&bytes);
            let _ = FromWindow::from_line(&text);
            let _ = ToWindow::from_line(&text);
        }
    }

    #[test]
    fn a_picture_survives() {
        let picture = Picture::new(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let mut bytes = Vec::new();
        write_picture(&mut bytes, &picture).unwrap();
        assert_eq!(read_picture(&mut bytes.as_slice()).unwrap(), Some(picture));
        assert_eq!(read_picture(&mut [].as_slice()), Ok(None));
        assert!(read_picture(&mut &bytes[..bytes.len() - 1]).is_err());
        assert!(read_picture(&mut b"picture 30000 30000\n".as_slice()).is_err());
    }

    #[test]
    fn plain_messages_survive() {
        for message in [
            FromWindow::PauseShortcut,
            FromWindow::TryShortcut(Purpose::Save, Shortcut::default()),
            FromWindow::DropShortcut(Purpose::Copy),
            FromWindow::Copied,
            FromWindow::Pin,
            FromWindow::SettingsChanged,
            FromWindow::KeepShortcut,
            FromWindow::ResumeShortcut,
            FromWindow::Restart,
            FromWindow::Update(Wish::Look),
            FromWindow::History(Source::Copied, Act::Pin(7)),
            FromWindow::History(Source::Copied, Act::Unpin(u64::MAX)),
            FromWindow::History(Source::Recent, Act::Remove(0)),
            FromWindow::History(Source::Recent, Act::Edit(3)),
            FromWindow::History(Source::Copied, Act::Clear),
            FromWindow::Do(Request::Search),
            FromWindow::Now(Request::Home),
            FromWindow::Tools,
            FromWindow::Record,
            FromWindow::Quit,
            FromWindow::Forget(None),
            FromWindow::Forget(Some("/a b.png".into())),
        ] {
            assert_eq!(FromWindow::from_line(&message.to_line()), Some(message));
        }
        for message in [
            ToWindow::ShortcutReady,
            ToWindow::ShortcutArrived,
            ToWindow::ShortcutIs(Purpose::Save, None),
            ToWindow::ShortcutIs(Purpose::Copy, Some("Press <Control>x".into())),
            ToWindow::SettingsChanged,
            ToWindow::Update(Stage::Failed("one\ntwo".into())),
            ToWindow::ShortcutFailed(Purpose::Record, "Taken.".into()),
            ToWindow::ComeForward,
            ToWindow::ShowTools,
            ToWindow::Recorded(3601),
            ToWindow::Show(Request::Ports),
            ToWindow::History(Source::Copied),
            ToWindow::History(Source::Recent),
            ToWindow::Close,
            ToWindow::Captures,
            ToWindow::Colors(vec![]),
            ToWindow::Colors(vec![[47, 111, 235], [0; 3]]),
            ToWindow::Running(Running::default()),
            ToWindow::Running(Running {
                awake: Awake::from_word("18:00@1767225600"),
                timer: Timer::from_word("1m30s@1767225601"),
            }),
            ToWindow::Rest,
            ToWindow::Resume,
            ToWindow::HistoryRefused("No\nroom.".into()),
            ToWindow::Open("/a \\n\nb.png".into()),
        ] {
            assert_eq!(ToWindow::from_line(&message.to_line()), Some(message));
        }
    }
}
