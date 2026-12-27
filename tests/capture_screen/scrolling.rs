//! Captures a page while it scrolls, and compares the long picture with the page.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use boomrust::core::selection::PointRect;

use super::*;

const PLACE: (i16, i16, u16, u16) = (200, 120, 640, 400);
const FROM: (i16, i16) = (240, 160);
const TO: (i16, i16) = (760, 471);
const SIZE: (u32, u32) = (520, 312);
/// How far the page scrolls.
const FAR: usize = 900;

/// The page: lines of made-up letters, each one different.
fn page(x: usize, y: usize) -> [u8; 3] {
    let is_line = y % 20 < 12 && x > 20;
    let seed = (x / 3 * 73_856_093) ^ (y / 3 * 19_349_663);
    if is_line && (seed.wrapping_mul(2_654_435_761) >> 13) & 3 == 0 {
        [30, 30, 60]
    } else {
        [250, 250, 245]
    }
}

/// A window in front of everything that shows a part of the page.
struct Page {
    /// How far it is scrolled.
    place: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Page {
    fn open() -> Self {
        let place = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (now, is_over) = (place.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let x11 = X11::connect().unwrap();
            let (left, top, width, height) = PLACE;
            let area = PointRect {
                x: left.into(),
                y: top.into(),
                width: width.into(),
                height: height.into(),
            };
            let mut board = Board::new(&x11, area, true, EventMask::NO_EVENT).unwrap();
            hide_pointer(&x11, board.window);
            x11.connection.map_window(board.window).unwrap();
            while !is_over.load(Ordering::Relaxed) {
                let place = now.load(Ordering::Relaxed);
                let frame = board.frame();
                for (n, pixel) in frame.pixels.iter_mut().enumerate() {
                    let (x, y) = (n % usize::from(width), n / usize::from(width));
                    let [r, g, b] = page(x, y + place);
                    *pixel = u32::from_be_bytes([255, r, g, b]);
                }
                let all = frame.area();
                board.show(&x11, &[all]).unwrap();
                x11.finish().unwrap();
                sleep(Duration::from_millis(15));
            }
            let _ = x11.connection.destroy_window(board.window);
            let _ = x11.finish();
        });
        Self {
            place,
            stop,
            thread: Some(thread),
        }
    }

    fn scroll_to(&self, end: usize) {
        let mut place = self.place.load(Ordering::Relaxed);
        while place < end {
            // 200 pixels a second. Runners that draw everything with their processor are slow.
            place = (place + 10).min(end);
            self.place.store(place, Ordering::Relaxed);
            sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Comes after a recording, so the desktop has been asked already.
pub fn test(desktop: &Desktop, program: &Program) {
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    let set = |on| file.save(&Change::Switch(Switch::Scrolling, on)).unwrap();
    set(true);
    // Opened later, it takes the keyboard from the capture screen on Sway. Opened earlier, it lies
    // above the capture screen on GNOME. The windows of real programs do neither.
    let is_gnome = is_slow_to_look();
    let mut window = None;
    if !is_gnome {
        window = Some(Page::open());
        wait_until("the page", || !desktop.is_free());
    }
    begin_capture(desktop, program);
    wait_until("the capture screen", || {
        program.helper("--select").is_some()
    });
    sleep(Duration::from_secs(2));
    desktop.drag(FROM, TO);
    sleep(Duration::from_millis(100));
    desktop.keep("9-scroll-button");
    let window = window.unwrap_or_else(Page::open);
    desktop.keys(&[CONTROL, L]);
    wait_until("the helper", || program.helper("--scroll").is_some());
    // The hint of the desktop goes away first.
    sleep(Duration::from_secs(7));
    window.scroll_to(FAR);
    sleep(Duration::from_secs(1));
    if let Some(id) = program.helper("--scroll") {
        tell_memory("scrolling", id);
    }
    begin_capture(desktop, program);
    wait_until("the end of the helper", || {
        program.helper("--scroll").is_none()
    });
    drop(window);
    wait_until("the editor", || {
        program.helper("--window editor").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(6));
    desktop.keep("9-scrolled");
    desktop.keys(&[CONTROL, C]);
    let size = (SIZE.0, SIZE.1 + FAR as u32);
    wait_until("the copy from the editor", || copied().size() == size);
    let (left, top) = ((FROM.0 - PLACE.0) as usize, (FROM.1 - PLACE.1) as usize);
    let picture = copied();
    for (n, pixel) in picture.rgba().as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (n % size.0 as usize, n / size.0 as usize);
        let real = self::page(left + x, top + y);
        let is_right = (0..3).all(|part| pixel[part].abs_diff(real[part]) <= 3);
        assert!(is_right, "{x}, {y}: {pixel:?} instead of {real:?}");
    }
    desktop.keys(&[CONTROL, W]);
    wait_until("the window to close", || {
        program.helper("--window editor").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
    set(false);
    println!(
        "ok: a page of {} x {} is captured while it scrolls",
        size.0, size.1
    );
}
