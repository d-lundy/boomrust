//! Messages in the corner of the screen, which the desktop shows: the countdown, "Copied" and
//! what went wrong.

use std::collections::HashMap;

use zbus::Variant;

use super::bus::{self, APP_ID};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Disappears when dropped.
pub struct Notice(u32);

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
    pub fn show(text: &str, before: Option<Self>) -> Option<Self> {
        let replaces = before.map_or(0, |before| {
            let id = before.0;
            std::mem::forget(before);
            id
        });
        show("boomrust", text, replaces, true).map(Self)
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        let _ = bus::call(SERVICE, PATH, SERVICE, "CloseNotification", &(self.0,));
    }
}

/// Shows a message that stays until the user has read it. Returns false if the desktop cannot.
pub fn tell(title: &str, text: &str) -> bool {
    show(title, text, 0, false).is_some()
}
