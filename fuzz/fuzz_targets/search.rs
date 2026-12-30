//! What is typed in quick search or pasted in the file check, and the files that describe programs on Linux. No text breaks it.
#![no_main]

use boomrust_fuzz::core::{calculator, checksum, dates, desktop_entry, files::LocalTime, search, timer, units};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (text, typed) = input;
    if let Some(result) = calculator::calculate(typed) {
        assert!(result.parse::<f64>().unwrap().is_finite());
    }
    let _ = units::convert(typed);
    let now = LocalTime {
        year: 2026,
        month: 12,
        day: 30,
        hour: 0,
        minute: 0,
        second: 0,
    };
    let _ = dates::answer(typed, now);
    let _ = timer::typed(typed);
    if let Some(Ok(sum)) = checksum::expected(text, typed) {
        assert_eq!(sum.len(), 64);
    }
    let _ = search::rank(text, typed);
    assert!(search::rank(typed, typed).is_some());
    let languages = desktop_entry::languages(typed);
    if let Some(found) = desktop_entry::read(text, &languages, &[typed]) {
        assert!(!found.command[0].is_empty());
    }
});
