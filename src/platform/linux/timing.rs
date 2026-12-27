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

pub fn mark(step: &'static str) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    log::step(step);
    if *ENABLED.get_or_init(|| std::env::var_os("BOOMRUST_TIMING").is_some()) {
        eprintln!("{} {step}", now());
    }
}
