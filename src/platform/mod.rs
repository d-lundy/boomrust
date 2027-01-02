//! Everything that talks to the operating system.
//!
//! Each system has its own folder, with the same public names: `run_tray`, `clipboard`, `clipboard_watch`, `text::SystemText`, `recognize`,
//! `codes`, `login`, `permission`, `install`, `stay_awake` and `system`.

#[doc(hidden)]
pub mod awake;
pub mod ending;
mod helper;
pub mod history;
pub mod library;
pub mod reader;
pub mod recent;
pub mod running;
pub mod scroll;
mod snap;
mod timer;
mod updates;

pub use updates::exist as updates_exist;

use crate::core::{request::Request, settings::Switch};

/// Why the process in the menu bar or the taskbar starts.
pub enum Start {
    /// Somebody opened boomrust, and wants to see it.
    ByHand,
    AtLogin,
    AfterRestart,
    /// The command line wants something, and boomrust did not run yet.
    For(Option<Request>),
}

/// Why a tool can't work on this computer.
pub fn tool_problem(tool: Switch) -> Option<&'static str> {
    match tool {
        Switch::ClipboardHistory => clipboard_watch::problem(),
        Switch::DrawOnScreen => drawing::problem(),
        Switch::SnapWindows => front_window::problem(),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use self::linux::*;
#[cfg(target_os = "macos")]
pub use self::macos::*;
#[cfg(windows)]
pub use self::windows::*;
