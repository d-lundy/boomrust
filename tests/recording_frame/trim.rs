//! Trims a video that a system's own recorder made.

use std::{
    fs::File,
    path::{Path, PathBuf},
};

use boomrust::core::trim::{Movie, nearest};

const SECOND: i64 = 1_000_000_000;

/// Cuts at the second place where the video can begin, and half a second before its end. Returns the new
/// video and its length in seconds.
pub fn cut(file: &Path) -> (PathBuf, f64) {
    let mut old = File::open(file).unwrap();
    let movie = Movie::read(&mut old).unwrap();
    let (starts, ends) = (movie.starts(), movie.ends());
    let seconds = |time: &i64| *time as f64 / SECOND as f64;
    let end = ends.last().unwrap();
    println!(
        "  {:.1} s with {} places to end, and these to begin: {:.2?}",
        seconds(end),
        ends.len(),
        starts.iter().map(seconds).collect::<Vec<_>>()
    );
    let from = *starts.get(1).unwrap_or(&starts[0]);
    let to = nearest(ends, end - SECOND / 2).unwrap();
    let new = file.with_extension("cut.mp4");
    movie
        .write(from, to, &mut old, &mut File::create(&new).unwrap())
        .unwrap();
    (new, seconds(&(to - from)))
}
