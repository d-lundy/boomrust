//! Optional timing output for tools/measure.py.
//!
//! `BOOMRUST_TIMING=1` prints steps to stderr. `BOOMRUST_BENCH=<n>` also makes the app start
//! `n` captures by itself, through the same code the shortcut uses. tools/measure.py uses it.
//! Released builds only have the first one.

use std::{ffi::OsString, sync::OnceLock};

use super::{capture_screen::Outcome, log};
use crate::core::selection::PixelRect;

/// Nanoseconds on the clock that macOS also uses for display times.
pub fn now() -> u64 {
    const CLOCK_UPTIME_RAW: u32 = 8;
    unsafe extern "C" {
        safe fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
}

/// A variable that only debug builds and those for measuring read. In a release, any program could
/// start boomrust with it and see the screen without the user's permission.
pub fn for_tests(name: &str) -> Option<OsString> {
    if cfg!(any(debug_assertions, feature = "measure")) {
        std::env::var_os(name)
    } else {
        None
    }
}

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("BOOMRUST_TIMING").is_some() || bench_runs() > 0)
}

pub fn bench_runs() -> u32 {
    static RUNS: OnceLock<u32> = OnceLock::new();
    *RUNS.get_or_init(|| number("BOOMRUST_BENCH").unwrap_or(0))
}

/// Milliseconds before the first capture, between captures, and that each stays open.
pub fn bench_times() -> (u64, u64, u64) {
    let time = |name, default| number(name).unwrap_or(default).into();
    (
        time("BOOMRUST_START", 1500),
        time("BOOMRUST_EVERY", 1200),
        time("BOOMRUST_HOLD", 300),
    )
}

fn number(name: &str) -> Option<u32> {
    for_tests(name)?.to_str()?.parse().ok()
}

/// What to do with each capture: `BOOMRUST_THEN=edit` opens the editor with 892 x 632 pixels,
/// or as many as `BOOMRUST_AREA=<width>x<height>` says.
pub fn bench_outcome() -> Outcome {
    let size = for_tests("BOOMRUST_AREA");
    let size = size
        .as_deref()
        .and_then(|size| size.to_str())
        .and_then(|size| {
            let (width, height) = size.split_once('x')?;
            Some((width.parse().ok()?, height.parse().ok()?))
        });
    let (width, height) = size.unwrap_or((892, 632));
    let area = PixelRect {
        x: 0,
        y: 0,
        width,
        height,
    };
    match for_tests("BOOMRUST_THEN")
        .as_deref()
        .and_then(|then| then.to_str())
    {
        Some("edit") => Outcome::Edit(area),
        // Not in the corner, so that the frame around it has all four sides.
        Some("record") => Outcome::Record(PixelRect {
            x: 100,
            y: 100,
            ..area
        }),
        Some("save") => Outcome::Save(area),
        _ => Outcome::Cancel,
    }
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
