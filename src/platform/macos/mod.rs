mod app;
#[doc(hidden)]
pub mod capture;
#[doc(hidden)]
pub mod capture_screen;
pub mod clipboard;
pub mod clipboard_watch;
pub mod delegate;
pub mod dialog;
pub mod drawing;
pub mod front_window;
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
mod push_button;
mod recognize;
#[doc(hidden)]
pub mod recorder;
#[doc(hidden)]
pub mod recording_frame;
#[path = "../unix/rename.rs"]
pub mod rename;
#[path = "../unix/requests.rs"]
pub mod requests;
#[doc(hidden)]
pub mod scrolled_area;
#[doc(hidden)]
pub mod stay_awake;
pub mod system;
pub mod text;
pub(super) mod timing;
pub mod trash;
mod tray;

use app::on_main_thread;
pub use app::{main_thread, run as run_tray};
pub use recognize::{codes, problem as text_problem, recognize};

#[global_allocator]
static ALLOCATOR: memory::Allocator = memory::Allocator;
#[doc(hidden)]
pub mod video_pictures;
