//! Messages in the corner of the screen, which the desktop shows: the countdown, "Copied" and
//! what went wrong.

use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread,
};

use zbus::Variant;

use super::bus::{self, APP_ID};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Disappears when dropped.
///
/// The desktop may take long to answer, for example while it starts, so a thread of its own talks to
/// it. Everything else goes on.
pub struct Notice(Sender<String>);

fn show(title: &str, text: &str, replaces: u32, is_short: bool) -> Option<u32> {
    // Desktops read the text as HTML.
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let mut hints: HashMap<&str, Variant> = HashMap::new();
    hints.insert("desktop-entry", APP_ID.into());
    if is_short {
        // It does not stay in the list of messages.
        hints.insert("transient", true.into());
    } else {
        // It stays until the user has seen it.
        hints.insert("urgency", 2u8.into());
    }
    let time = if is_short { 2000 } else { 0 };
    let actions: [&str; 0] = [];
    let body = (
        "boomrust",
        replaces,
        APP_ID,
        title,
        text,
        actions.as_slice(),
        hints,
        time,
    );
    let answer = bus::call(SERVICE, PATH, SERVICE, "Notify", &body).ok()?;
    answer.body().deserialize().ok()
}

impl Notice {
    /// Shows a short text, in the place of an earlier one.
    pub fn show(text: &str, before: Option<Self>) -> Self {
        let notice = before.unwrap_or_else(|| {
            let (sender, texts) = channel();
            thread::spawn(move || keep_shown(&texts));
            Self(sender)
        });
        let _ = notice.0.send(text.to_owned());
        notice
    }
}

/// Shows each text in the place of the one before, until the notice is dropped.
fn keep_shown(texts: &Receiver<String>) {
    let mut shown = 0;
    while let Some(text) = newest(texts) {
        shown = show("boomrust", &text, shown, true).unwrap_or(0);
    }
    if shown != 0 {
        let _ = bus::call(SERVICE, PATH, SERVICE, "CloseNotification", &(shown,));
    }
}

/// Waits for a text, and leaves out those that are already old. `None` once nobody wants one any more.
fn newest(texts: &Receiver<String>) -> Option<String> {
    let mut text = texts.recv().ok()?;
    loop {
        match texts.try_recv() {
            Ok(newer) => text = newer,
            Err(TryRecvError::Empty) => return Some(text),
            Err(TryRecvError::Disconnected) => return None,
        }
    }
}

/// Shows a message that stays until the user has read it. Returns false if the desktop cannot.
pub fn tell(title: &str, text: &str) -> bool {
    show(title, text, 0, false).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_text_is_shown() {
        let (sender, texts) = channel();
        for text in ["one", "two", "three"] {
            sender.send(text.to_owned()).unwrap();
        }
        assert_eq!(newest(&texts).as_deref(), Some("three"));
        sender.send("four".to_owned()).unwrap();
        drop(sender);
        assert_eq!(newest(&texts), None, "nobody wants it any more");
    }
}
