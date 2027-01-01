mod app;
mod bus;
#[doc(hidden)]
pub mod canvas;
#[doc(hidden)]
pub mod capture;
#[doc(hidden)]
pub mod capture_screen;
pub mod clipboard;
pub mod clipboard_watch;
pub mod delegate;
pub mod desktop_keys;
pub mod dialog;
pub mod drawing;
mod events;
pub mod front_window;
mod gstreamer;
mod identity;
pub mod install;
pub mod key_store;
pub mod keyboard;
#[path = "../unix/link.rs"]
mod link;
#[path = "../unix/log.rs"]
mod log;
pub mod login;
#[path = "../unix/memory.rs"]
mod memory;
pub mod monitor;
mod notice;
#[path = "../unix/own_files.rs"]
mod own_files;
pub mod permission;
#[doc(hidden)]
pub mod pin;
pub mod ports;
pub mod programs;
mod recognize;
pub mod recorder;
mod recording_frame;
#[path = "../unix/rename.rs"]
pub mod rename;
#[path = "../unix/requests.rs"]
pub mod requests;
mod screencast;
#[doc(hidden)]
pub mod scrolled_area;
#[doc(hidden)]
pub mod select;
mod shared;
mod shortcuts;
#[doc(hidden)]
pub mod stay_awake;
pub mod system;
pub mod text;
pub(super) mod timing;
pub mod trash;
mod tray;
#[doc(hidden)]
pub mod wayland;
#[doc(hidden)]
pub mod x11;

pub use crate::core::qr::codes;
pub use app::run as run_tray;
pub use bus::APP_ID;
use events::on_main_thread;
pub use events::{MainThread, main_thread};
pub use recognize::{problem as text_problem, recognize};
pub use tray::has_panel;

#[global_allocator]
static ALLOCATOR: memory::Allocator = memory::Allocator;
#[doc(hidden)]
pub mod video_pictures;
