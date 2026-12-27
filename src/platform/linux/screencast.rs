//! Asks a Wayland desktop for a stream of pictures of a display. The desktop decides, usually with a
//! dialog, and can remember the answer.

use std::{
    collections::HashMap,
    os::fd::OwnedFd,
    sync::atomic::{AtomicBool, Ordering},
};

use zbus::{MatchRule, ObjectPath, OwnedVariant, Variant, message::Type};

use super::{
    bus::{self, Answer, Listening, Options, Results},
    own_files::recording_answers_file,
};
use crate::core::files;

const NAME: &str = "ScreenCast";
const MISSING: &str = "This desktop has no way to record the screen. On Sway and similar desktops, \
                       install the package \"xdg-desktop-portal-wlr\".";
const REFUSED: &str = "The desktop did not allow it.";

/// Pictures of a display, from PipeWire.
pub struct Cast {
    /// The way to PipeWire.
    pub remote: OwnedFd,
    /// The number of the stream there.
    pub node: u32,
}

/// Set when the user ends the recording with the desktop's own button.
static ENDED: AtomicBool = AtomicBool::new(false);

/// Set when the desktop gets an answer from before, so that it does not have to ask.
static ANSWERED: AtomicBool = AtomicBool::new(false);

pub fn has_answer() -> bool {
    ANSWERED.load(Ordering::Relaxed)
}

pub fn has_ended() -> bool {
    ENDED.load(Ordering::Relaxed)
}

/// Asks for the display with this name, whose top left corner is at `place`. `is_only` says that
/// there is no other one. `None` means that the user cancelled.
pub fn ask(
    display: &str,
    place: (f64, f64),
    is_only: bool,
    with_pointer: bool,
) -> Result<Option<Cast>, String> {
    let failed = |error: zbus::Error| format!("The desktop did not answer: {error}");
    let version = bus::portal_number(NAME, "version").ok_or(MISSING)?;
    let mut options = Options::new();
    options.insert("session_handle_token", bus::token().into());
    let created = bus::ask_portal(NAME, "CreateSession", options, |options| (options,));
    let Answer::Yes(mut created) = created.map_err(failed)? else {
        return Err(REFUSED.into());
    };
    let session = take_text(&mut created, "session_handle").ok_or(REFUSED)?;
    let session = ObjectPath::try_from(session).map_err(|_| REFUSED)?;
    listen_for_end(&session).map_err(failed)?;

    let answers = std::fs::read_to_string(recording_answers_file()).unwrap_or_default();
    let mut answers = Answers::parse(&answers);
    let mut options = Options::new();
    options.insert("types", DISPLAYS.into());
    // Then the mouse pointer is part of the pictures. Without this, it is not.
    const EMBEDDED: u32 = 2;
    let pointers = bus::portal_number(NAME, "AvailableCursorModes").unwrap_or(0);
    if with_pointer && pointers & EMBEDDED != 0 {
        options.insert("cursor_mode", EMBEDDED.into());
    }
    if version >= 4 {
        const UNTIL_REVOKED: u32 = 2;
        options.insert("persist_mode", UNTIL_REVOKED.into());
        if let Some(token) = answers.get(display) {
            options.insert("restore_token", token.to_owned().into());
            ANSWERED.store(true, Ordering::Relaxed);
        }
    }
    let selected = bus::ask_portal(NAME, "SelectSources", options, |options| {
        (session.clone(), options)
    });
    let Answer::Yes(_) = selected.map_err(failed)? else {
        return Err(REFUSED.into());
    };

    let started = bus::ask_portal(NAME, "Start", Options::new(), |options| {
        (session.clone(), "", options)
    });
    let mut started = match started.map_err(failed)? {
        Answer::Yes(started) => started,
        Answer::Cancelled => return Ok(None),
        Answer::No => return Err(REFUSED.into()),
    };
    let token = take_text(&mut started, "restore_token");
    let streams = started.remove("streams").map(Variant::from);
    let streams = streams.and_then(|streams| Vec::<Stream>::try_from(streams).ok());
    let (node, look) = streams.unwrap_or_default().pop().ok_or(REFUSED)?;
    // KDE also offers a new display that does not exist.
    let is_display = kind(&look).is_none_or(|kind| kind == DISPLAYS);
    let is_right = is_display && (is_only || position(&look).is_none_or(|at| is_near(at, place)));
    // An answer for another display must not count the next time.
    answers.set(display, token.filter(|_| is_right).as_deref());
    // Without the file, the desktop only asks again.
    let _ = files::replace(&recording_answers_file(), answers.to_text().as_bytes());
    if !is_right {
        return Err(format!(
            "The desktop was allowed to show another display than the one with your selection. \
             Record again, and choose the display {display}."
        ));
    }
    let body = (session, Options::new());
    let remote = bus::portal(NAME, "OpenPipeWireRemote", &body).map_err(failed)?;
    let remote: zbus::OwnedFd = remote.body().deserialize().map_err(failed)?;
    Ok(Some(Cast {
        remote: remote.into(),
        node,
    }))
}

/// The kind of source that is a display.
const DISPLAYS: u32 = 1;

type Stream = (u32, HashMap<String, OwnedVariant>);

fn take_text(results: &mut Results, name: &str) -> Option<String> {
    String::try_from(results.remove(name)?).ok()
}

fn listen_for_end(session: &ObjectPath) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Session")
        .member("Closed")
        .path(session.to_string())
        .build()?;
    bus::listen(rule.into_owned(), |_| ENDED.store(true, Ordering::Relaxed))
        .map(Listening::until_the_end)
}

fn kind(look: &HashMap<String, OwnedVariant>) -> Option<u32> {
    u32::try_from(look.get("source_type")?.try_clone().ok()?).ok()
}

fn position(look: &HashMap<String, OwnedVariant>) -> Option<(i32, i32)> {
    let position = look.get("position")?.try_clone().ok()?;
    <(i32, i32)>::try_from(position).ok()
}

/// Desktops round places in their own ways.
fn is_near(at: (i32, i32), place: (f64, f64)) -> bool {
    (f64::from(at.0) - place.0).abs() <= 2.0 && (f64::from(at.1) - place.1).abs() <= 2.0
}

/// What lets boomrust record a display again without a question, one line for each display.
#[derive(Debug, Default, PartialEq)]
struct Answers(Vec<(String, String)>);

impl Answers {
    fn parse(text: &str) -> Self {
        let lines = text.lines().filter_map(|line| line.split_once(' '));
        Self(
            lines
                .map(|(name, token)| (name.into(), token.into()))
                .collect(),
        )
    }

    fn to_text(&self) -> String {
        let lines = self.0.iter();
        lines
            .map(|(name, token)| format!("{name} {token}\n"))
            .collect()
    }

    fn get(&self, display: &str) -> Option<&str> {
        let mut known = self.0.iter();
        known
            .find(|(name, _)| name == display)
            .map(|(_, token)| token.as_str())
    }

    /// Each token works only once, so the old one goes in any case.
    fn set(&mut self, display: &str, token: Option<&str>) {
        self.0.retain(|(name, _)| name != display);
        if let Some(token) = token.filter(|token| !token.contains('\n')) {
            self.0.push((display.into(), token.into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_kept_for_each_display() {
        let mut answers = Answers::default();
        answers.set("DP-1", Some("one two"));
        answers.set("HDMI-A-1", Some("three"));
        answers.set("DP-1", Some("four"));
        let again = Answers::parse(&answers.to_text());
        assert_eq!(again, answers);
        assert_eq!(again.get("DP-1"), Some("four"));
        answers.set("DP-1", None);
        assert_eq!(answers.get("DP-1"), None);
        assert_eq!(answers.get("HDMI-A-1"), Some("three"));
        assert_eq!(Answers::parse("nonsense\n"), Answers::default());
    }

    #[test]
    fn the_right_display_may_be_rounded() {
        assert!(is_near((1707, 0), (1706.67, 0.0)));
        assert!(!is_near((0, 0), (1920.0, 0.0)));
    }
}
