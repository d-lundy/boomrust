//! A log to look for problems, which the user has to turn on.
//!
//! It holds times and sizes. Never put anything in it that came from the user: no text from
//! pictures, no file names, no commands and no error messages, which can contain them.

use std::{
    cell::Cell, fmt::Arguments, fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt,
    time::Instant,
};

use super::system;

/// The log starts again when it gets this long.
const MAX_BYTES: u64 = 1024 * 1024;

thread_local! {
    /// The menu bar process writes only on its main thread, so other threads stay silent.
    static ON: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn turn(on: bool) {
    if ON.replace(on) != on && on {
        write(format_args!("boomrust {}", env!("CARGO_PKG_VERSION")));
    }
}

/// Writes a step, and the time since the last line.
pub fn step(name: &'static str) {
    write(format_args!("{name}"));
}

pub fn size(name: &'static str, (width, height): (u32, u32)) {
    write(format_args!("{name} {width} x {height}"));
}

fn write(what: Arguments) {
    if !ON.get() {
        return;
    }
    let now = Instant::now();
    let since = LAST
        .replace(Some(now))
        .map_or(0.0, |last| (now - last).as_secs_f64() * 1000.0);
    let path = system::log_file();
    let is_full = std::fs::metadata(&path).is_ok_and(|file| file.len() > MAX_BYTES);
    let file = OpenOptions::new()
        .create(true)
        .append(!is_full)
        .write(true)
        .truncate(is_full)
        .mode(0o600)
        .open(path);
    // A log that can't be written must not get in the way.
    if let Ok(mut file) = file {
        let time = system::local_time();
        let _ = file.write_all(
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  +{since:.1} ms  {what}\n",
                time.year, time.month, time.day, time.hour, time.minute, time.second
            )
            .as_bytes(),
        );
    }
}
