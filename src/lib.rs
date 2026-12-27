//! boomrust, a small toolbox: screenshots, recordings, colors and text from the screen.

pub mod core;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub mod platform;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub mod ui;
