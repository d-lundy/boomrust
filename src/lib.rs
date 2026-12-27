//! boomrust, a small toolbox: screenshots, screen recordings and a color picker.

pub mod core;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub mod platform;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub mod ui;
