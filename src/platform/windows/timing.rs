//! Optional timing output for tools/measure.ps1.
//!
//! `BOOMRUST_TIMING=1` prints steps to stderr. `BOOMRUST_BENCH=<n>` also makes the app start
//! `n` captures by itself, through the same code the shortcut uses. tools/measure.ps1 uses it.

use std::sync::OnceLock;

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use super::{capture_screen::Outcome, log};
use crate::core::selection::PixelRect;

/// Nanoseconds on the clock that the programs in `tools` use too.
pub fn now() -> u64 {
    let mut ticks = 0;
    let mut each_second = 0;
    // SAFETY: both only write one number. They never fail.
    unsafe {
        let _ = QueryPerformanceCounter(&mut ticks);
        let _ = QueryPerformanceFrequency(&mut each_second);
    }
    (i128::from(ticks) * 1_000_000_000 / i128::from(each_second.max(1))) as u64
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
pub fn bench_times() -> (u32, u32, u32) {
    let time = |name, default| number(name).unwrap_or(default);
    (
        time("BOOMRUST_START", 1500),
        time("BOOMRUST_EVERY", 1200),
        time("BOOMRUST_HOLD", 300),
    )
}

fn number(name: &str) -> Option<u32> {
    std::env::var(name).ok()?.parse().ok()
}

/// What to do with each capture: `BOOMRUST_THEN=edit` opens the editor with 892 x 632 pixels,
/// or as many as `BOOMRUST_AREA=<width>x<height>` says.
pub fn bench_outcome() -> Outcome {
    let size = std::env::var("BOOMRUST_AREA").ok();
    let size = size.as_deref().and_then(|size| {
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
    match std::env::var("BOOMRUST_THEN").as_deref() {
        Ok("edit") => Outcome::Edit(area),
        // Not in the corner, so that the frame around it has all four sides.
        Ok("record") => Outcome::Record(PixelRect {
            x: 100,
            y: 100,
            ..area
        }),
        Ok("save") => Outcome::Save(area),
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
