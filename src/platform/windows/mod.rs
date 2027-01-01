mod app;
#[doc(hidden)]
pub mod capture;
#[doc(hidden)]
pub mod capture_screen;
pub mod clipboard;
pub mod clipboard_watch;
pub mod console;
pub mod delegate;
pub mod dialog;
pub mod drawing;
#[doc(hidden)]
pub mod events;
pub mod first_frame;
pub mod front_window;
pub mod graphics;
pub mod install;
pub mod key_store;
pub mod keyboard;
mod link;
mod log;
pub mod login;
pub mod monitor;
mod notice;
pub mod paint;
pub mod permission;
#[doc(hidden)]
pub mod pin;
pub mod ports;
pub mod programs;
mod recognize;
pub mod recorder;
#[doc(hidden)]
pub mod recording_frame;
pub mod rename;
pub mod requests;
#[doc(hidden)]
pub mod scrolled_area;
mod sound;
#[doc(hidden)]
pub mod stay_awake;
pub mod system;
pub mod text;
pub mod timing;
pub mod trash;
mod tray;
mod video;

pub use crate::core::qr::codes;
pub use app::run as run_tray;
pub use events::{MainThread, main_thread};
pub use recognize::{problem as text_problem, recognize};
#[doc(hidden)]
pub mod video_pictures;
