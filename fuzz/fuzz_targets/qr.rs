//! Pictures from the screen can hold anything. Where the library itself gives up, boomrust starts a new
//! process that reads only the text, so that is no find.
#![no_main]

use boomrust_fuzz::core::{picture::Picture, qr, reading};
use libfuzzer_sys::fuzz_target;

fuzz_target!(init: {
    let stop = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let is_the_library = |place: &std::panic::Location| place.file().contains("rqrr-");
        if !panic.location().is_some_and(is_the_library) {
            stop(panic);
        }
    }));
}, |bytes: &[u8]| {
    let _ = reading::read_answer(&String::from_utf8_lossy(bytes));
    let Some((&width, bits)) = bytes.split_first() else {
        return;
    };
    // One bit for each pixel, so that small inputs make pictures large enough for a code.
    let width = usize::from(width).max(21);
    let height = bits.len() * 8 / width;
    if height == 0 {
        return;
    }
    let rgba = (0..width * height)
        .flat_map(|n| {
            let gray = if bits[n / 8] >> (n % 8) & 1 == 1 { 0 } else { 255 };
            [gray, gray, gray, 255]
        })
        .collect();
    let picture = Picture::new(width as u32, height as u32, rgba).unwrap();
    let _ = std::panic::catch_unwind(|| qr::codes(&picture));
});
