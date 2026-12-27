//! Records with the frame around the area, and looks at every pixel of the videos: nothing of the
//! frame may be in them. Shows a green window under it, so nothing private gets into a picture.
//!
//! Linux does the same as a part of `capture_screen`, because it needs a whole virtual desktop.

#[cfg(target_os = "macos")]
#[path = "recording_frame/macos.rs"]
mod system;

#[cfg(windows)]
#[path = "recording_frame/windows.rs"]
mod system;

#[cfg(not(target_os = "linux"))]
#[path = "recording_frame/check.rs"]
mod check;

#[cfg(not(target_os = "linux"))]
#[path = "recording_frame/trim.rs"]
mod trim;

#[cfg(not(target_os = "linux"))]
#[path = "recording_frame/scroll.rs"]
mod scroll;

fn main() {
    #[cfg(not(target_os = "linux"))]
    system::main();
}
