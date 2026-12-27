//! Tests of the real windows. Each system has its own, because the windows are the system's own.

#[cfg(target_os = "macos")]
#[path = "capture_screen/macos.rs"]
mod system;

#[cfg(target_os = "linux")]
#[path = "capture_screen/hands.rs"]
mod hands;

#[cfg(target_os = "linux")]
#[path = "capture_screen/linux.rs"]
mod system;

#[cfg(windows)]
#[path = "capture_screen/windows.rs"]
mod system;

#[path = "capture_screen/tools.rs"]
mod tools;

fn main() {
    system::main();
}
