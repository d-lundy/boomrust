//! Opens any bytes as a picture, the way image files and clipboard pictures arrive.
#![no_main]

use boomrust_fuzz::core::{
    convert,
    files::{self, Format},
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let _ = files::is_complete_video(&mut std::io::Cursor::new(bytes));
    let Ok(picture) = files::decode(bytes) else {
        return;
    };
    let (width, height) = picture.size();
    assert_eq!(picture.rgba().len(), width as usize * height as usize * 4);
    let small = convert::resized(&picture, 50).expect("any picture can be smaller").size();
    assert_eq!(small.0.max(small.1), width.max(height).min(50));
    // Saving big pictures is slow and finds nothing more.
    if u64::from(width) * u64::from(height) < 10_000 {
        for format in Format::ALL {
            let saved = files::encode(&picture, format, 90).expect("any picture can be saved");
            let again = files::decode(&saved).expect("a saved picture opens");
            assert_eq!(again.size(), picture.size());
            if format != Format::Jpeg {
                assert_eq!(again, picture, "{format:?} keeps every pixel");
            }
        }
    }
});
