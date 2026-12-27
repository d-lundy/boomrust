//! Whether the desktop lets boomrust capture the screen. X11 and desktops with wlroots' protocols let
//! every program do that. The others ask the user once and remember the answer.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};

use zbus::OwnedVariant;

use super::{
    bus::{self, APP_ID},
    system, wayland,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Granted,
    /// Only on macOS.
    NeedsRestart,
    Missing,
}

const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const STORE_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
/// The name of the list, and of the permission in it.
const NAME: &str = "screenshot";

/// Whether the user has to allow captures at all.
pub fn is_needed() -> bool {
    static NEEDED: OnceLock<bool> = OnceLock::new();
    *NEEDED.get_or_init(|| system::has_wayland() && wayland::needs_portal())
}

pub fn granted() -> bool {
    check() == Permission::Granted
}

pub fn check() -> Permission {
    if !is_needed() || answer().as_deref() == Some("yes") {
        Permission::Granted
    } else {
        Permission::Missing
    }
}

/// What the user said before.
fn answer() -> Option<String> {
    let found = bus::call(STORE, STORE_PATH, STORE, "Lookup", &(NAME, NAME)).ok()?;
    let (answers, _): (HashMap<String, Vec<String>>, OwnedVariant) =
        found.body().deserialize().ok()?;
    answers.get(APP_ID)?.first().cloned()
}

/// Lets the desktop ask the user. GNOME shows the question only over the window of the program that
/// asks, so this works only from a window.
pub fn request() {
    /// One question at a time.
    static ASKING: Mutex<()> = Mutex::new(());
    std::thread::spawn(|| {
        let Ok(_one) = ASKING.try_lock().or_else(|error| match error {
            std::sync::TryLockError::Poisoned(broken) => Ok(PoisonError::into_inner(broken)),
            std::sync::TryLockError::WouldBlock => Err(()),
        }) else {
            return;
        };
        if answer().is_some() {
            // The desktop never asks twice. The user wants to answer again, so it has to forget.
            let body = (NAME, NAME, APP_ID);
            let _ = bus::call(STORE, STORE_PATH, STORE, "DeletePermission", &body);
        }
        wayland::ask_portal();
    });
}
