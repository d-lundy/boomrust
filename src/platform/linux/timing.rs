//! Optional timing output. `BOOMRUST_TIMING=1` prints steps to stderr, with nanoseconds on a clock that
//! all processes share.

use std::sync::OnceLock;

use super::log;

fn now() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the system writes one time.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("BOOMRUST_TIMING").is_some())
}

pub fn mark(step: &'static str) {
    log::step(step);
    if enabled() {
        eprintln!("{} {step}", now());
    }
}

/// Says how much the clipboard history has, for its test. What it is stays secret.
pub fn tell_history(entries: usize, pictures: usize) {
    if enabled() {
        let line = format!("history: {entries} entries, {pictures} pictures\n");
        eprint!("{}", line.as_str());
    }
}

/// Says that the time is up, for the test of the timer.
pub fn tell_timer(message: &str) {
    if enabled() {
        let line = format!("timer: {message}\n");
        eprint!("{}", line.as_str());
    }
}

/// Says what runs for the tools, for the test that turns them on and off.
pub fn tell_in_use(shortcuts: usize, listeners: usize) {
    if enabled() {
        // In one piece, because windows and drivers write to the same place.
        let line = format!("in use: {shortcuts} shortcuts, {listeners} listeners\n");
        eprint!("{}", line.as_str());
    }
}
