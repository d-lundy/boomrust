//! A video can be damaged or made by any program. Whatever can be read can also be cut, and boomrust can
//! read what it wrote.
#![no_main]

use std::io::Cursor;

use boomrust_fuzz::core::trim::Movie;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let Some(([first, last], file)) = bytes.split_last_chunk::<2>().map(|(a, b)| (*b, a)) else {
        return;
    };
    let Ok(movie) = Movie::read(&mut Cursor::new(file)) else {
        return;
    };
    let from = movie.starts()[usize::from(first) % movie.starts().len()];
    let to = movie.ends()[usize::from(last) % movie.ends().len()];
    let mut new = Vec::new();
    // Pieces that say they are all at the same place would make a small file huge.
    if file.len() < 65_536 && movie.write(from, to, &mut Cursor::new(file), &mut new).is_ok() {
        let again = Movie::read(&mut Cursor::new(&new)).expect("it can be read again");
        assert!(!again.starts().is_empty());
    }
});
