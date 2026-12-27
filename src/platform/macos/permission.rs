//! The macOS Screen Recording permission.

use std::process::Command;

use objc2_app_kit::NSWorkspace;
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSURL, ns_string};

/// Whether the user has to allow captures at all.
pub const fn is_needed() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Granted,
    /// Granted while boomrust was running, so it works only after a restart.
    NeedsRestart,
    Missing,
}

/// Without the permission macOS hands over a picture with no windows and no error,
/// so this runs before every capture.
pub fn granted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// macOS tells a running program only what was true when it started. If that was "no", this
/// asks a new process.
pub fn check() -> Permission {
    if granted() {
        return Permission::Granted;
    }
    let fresh = std::env::current_exe()
        .and_then(|program| Command::new(program).arg("--check-permission").status());
    match fresh {
        Ok(status) if status.success() => Permission::NeedsRestart,
        _ => Permission::Missing,
    }
}

/// Asks macOS for the permission and opens its settings page. Asking also puts boomrust on
/// the list there.
pub fn request() {
    CGRequestScreenCaptureAccess();
    let page =
        ns_string!("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture");
    if let Some(url) = NSURL::URLWithString(page) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
