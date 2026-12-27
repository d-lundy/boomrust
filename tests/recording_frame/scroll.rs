//! Runs `boomrust --scroll` while a page scrolls, and compares the long picture with the page.

use std::{
    io::BufReader,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use boomrust::{
    core::{message, recording::Recording},
    platform::scrolled_area::Source,
};

/// How far the page scrolls.
const FAR: usize = 700;

/// The page: lines of made-up letters, each one different.
pub fn page(x: usize, y: usize) -> [u8; 3] {
    let seed = (x / 3 * 73_856_093) ^ (y / 3 * 19_349_663);
    if y % 20 < 12 && x > 20 && (seed.wrapping_mul(2_654_435_761) >> 13) & 3 == 0 {
        [30, 30, 60]
    } else {
        [250, 250, 245]
    }
}

/// `show` paints the area with the page, scrolled so far.
pub fn check(what: &Recording, show: impl Fn(usize)) {
    show(0);
    sleep(Duration::from_millis(300));
    let mut source = Source::open(&what.area_line()).unwrap().unwrap();
    let first = source.picture().unwrap();
    for _ in 0..3 {
        let start = Instant::now();
        let same = source.picture().unwrap();
        println!("  one picture takes {} ms", start.elapsed().as_millis());
        assert!(same.rgba() == first.rgba(), "the page stands still");
    }
    let mut helper = Command::new(env!("CARGO_BIN_EXE_boomrust"))
        .args(["--scroll", "free", &what.area_line()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = helper.stdin.take();
    let mut output = BufReader::new(helper.stdout.take().unwrap());
    assert_eq!(message::read_line(&mut output).as_deref(), Some("started"));
    for place in (0..=FAR).step_by(10) {
        show(place);
        sleep(Duration::from_millis(40));
    }
    sleep(Duration::from_secs(1));
    drop(input);
    assert_eq!(message::read_line(&mut output).as_deref(), Some("ended"));
    let picture = message::read_picture(&mut output).unwrap().unwrap();
    assert!(helper.wait().unwrap().success());
    let (width, height) = what.pixels;
    assert_eq!(picture.size(), (width, height + FAR as u32));
    for (n, pixel) in picture.rgba().as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (n % width as usize, n / width as usize);
        let real = page(x, y);
        let is_right = (0..3).all(|part| pixel[part].abs_diff(real[part]) <= 3);
        assert!(is_right, "{x}, {y}: {pixel:?} instead of {real:?}");
    }
    println!("ok: a page is captured while it scrolls");
}
