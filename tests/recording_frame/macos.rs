use std::{
    cell::RefCell,
    path::Path,
    time::{Duration, Instant},
};

use boomrust::{
    core::{recording::Recording, selection::PixelRect},
    platform::{
        capture, permission,
        recorder::{News, Recorder},
        recording_frame::RecordingFrame,
    },
};
use objc2::{
    AnyThread, MainThreadMarker, MainThreadOnly, Message, rc::Retained, runtime::AnyObject,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSPanel, NSScreen,
    NSStatusWindowLevel, NSWindow, NSWindowStyleMask,
};
use objc2_av_foundation::{AVAsset, AVAssetImageGenerator};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGEvent, CGImage,
    CGImageAlphaInfo, CGWarpMouseCursorPosition, kCGColorSpaceSRGB,
};
use objc2_core_media::{CMTime, kCMTimeZero};
use objc2_foundation::{
    NSDate, NSNumber, NSPoint, NSRect, NSRunLoop, NSSize, NSString, NSURL, ns_string,
};
use objc2_quartz_core::{CALayer, CATransaction};

use super::{
    check::{Frame, GREEN},
    scroll,
    trim::cut,
};

thread_local! {
    static NEWS: RefCell<Vec<News>> = const { RefCell::new(Vec::new()) };
}

pub fn main() {
    let mtm = MainThreadMarker::new().expect("a test with its own main uses the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let screen = NSScreen::screens(mtm).firstObject().expect("a display");
    let scale = screen.backingScaleFactor();
    let all = screen.frame();
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))
        .and_then(|number| number.downcast::<NSNumber>().ok());
    let display = number.expect("every display has a number").as_u32();
    let green = Green::cover(mtm, all);
    wait(Duration::from_millis(300));

    // The whole display has no room for a frame.
    let pixels = |points: f64| (points * scale).round() as u32;
    let whole = PixelRect {
        x: 0,
        y: 0,
        width: pixels(all.size.width),
        height: pixels(all.size.height),
    };
    let what = Recording::new(display, whole, scale);
    let frame = RecordingFrame::show(mtm, &what).expect("the display is there");
    assert_eq!(frame.windows().count(), 0);
    drop(frame);
    println!("ok: a whole display has no frame");

    let area = PixelRect {
        x: 301,
        y: 203,
        width: 341,
        height: 227,
    };
    let what = Recording::new(display, area, scale);
    let frame = RecordingFrame::show(mtm, &what).expect("the display is there");
    lets_everything_through(mtm, &frame, all, &green);
    println!("ok: clicks go through the frame, and it never gets the keyboard");
    let windows: Vec<_> = frame.windows().map(|window| window.retain()).collect();
    drop(frame);
    assert!(windows.iter().all(|window| !window.isVisible()));
    println!("ok: the frame goes away");
    assert!(RecordingFrame::show(mtm, &Recording::new(u32::MAX, area, scale)).is_none());
    println!("ok: a display that is gone has no frame");

    if !permission::granted() {
        println!("SKIPPED: the videos, because this program may not record the screen");
        return;
    }
    capture::list_displays(|_| ());
    wait_until("the list of displays", || {
        capture::known_display(display).is_some()
    });
    // The videos show it, so it goes where none of them looks.
    let pointer = Pointer::put_away(f64::from(whole.height) / scale - 100.0);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("test.mp4");
    let at = |x, y, width, height| PixelRect {
        x,
        y,
        width,
        height,
    };
    let (across, down) = (whole.width, whole.height);
    for (name, area) in [
        ("odd place and size", area),
        ("even place and size", at(300, 200, 340, 226)),
        ("tiny", at(411, 307, 33, 35)),
        ("top left corner", at(0, 0, 301, 201)),
        (
            "bottom right corner",
            at(across - 301, down - 201, 301, 201),
        ),
        ("one pixel from the edge", at(1, 1, 301, 201)),
        ("full width", at(0, 300, across, 101)),
    ] {
        let what = Recording::new(display, area, scale);
        let without = record(mtm, None, &what, &file);
        let frame = record(mtm, Some(&what), &what, &file);
        let last = frame.last().expect("a video has pictures");
        assert_eq!(
            (last.width, last.height),
            (what.pixels.0 as usize, what.pixels.1 as usize)
        );
        for (at, (picture, other)) in frame.iter().zip(&without).enumerate() {
            let name = format!("{name}, picture {} of {}", at + 1, frame.len());
            picture.is_like(other, &name);
        }
    }
    // The same with a video that is larger than the framed area. It has to show the frame, or the
    // checks above would say nothing.
    let margin = pixels(8.0);
    let framed = at(300, 200, 340, 226);
    let around = at(
        300 - margin,
        200 - margin,
        340 + 2 * margin,
        226 + 2 * margin,
    );
    let (framed, around) = (
        Recording::new(display, framed, scale),
        Recording::new(display, around, scale),
    );
    for picture in record(mtm, Some(&framed), &around, &file) {
        picture.has_frame("with its surroundings", margin as usize);
    }
    println!("ok: no video shows the frame");
    trims(&Recording::new(display, area, scale), &file);
    let page = Recording::new(display, at(300, 200, 500, 300), scale);
    let layer = green.page_layer(&page, scale);
    scroll::check(&page, |place| {
        let image = page_image(page.pixels, place);
        let image: &AnyObject = image.as_ref();
        CATransaction::begin();
        // Otherwise, macOS fades from one picture to the next.
        CATransaction::setDisableActions(true);
        // SAFETY: a CGImage is a documented value for `contents`.
        unsafe { layer.setContents(Some(image)) };
        CATransaction::commit();
        CATransaction::flush();
    });
    drop(pointer);
}

fn lets_everything_through(
    mtm: MainThreadMarker,
    frame: &RecordingFrame,
    all: NSRect,
    green: &Green,
) {
    assert_eq!(frame.windows().count(), 4);
    for window in frame.windows() {
        assert!(window.isVisible());
        assert!(!window.canBecomeKeyWindow() || !window.isKeyWindow());
        assert!(!window.isMainWindow());
        let place = window.frame();
        assert!(place.origin.x >= all.origin.x && place.origin.y >= all.origin.y);
        let middle = place.mid();
        let hit = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(middle, 0, mtm);
        assert_eq!(hit, green.0.windowNumber(), "a click would hit the frame");
    }
    assert!(!NSApplication::sharedApplication(mtm).isActive());
}

/// Records for a moment, with the frame around `framed`, and gives the first and the last picture.
fn record(
    mtm: MainThreadMarker,
    framed: Option<&Recording>,
    what: &Recording,
    file: &Path,
) -> Vec<Frame> {
    let _ = std::fs::remove_file(file);
    let frame = framed.and_then(|framed| RecordingFrame::show(mtm, framed));
    wait(Duration::from_millis(100));
    let recorder = begin(what, file);
    wait(Duration::from_millis(800));
    end(&recorder);
    drop(frame);
    pictures(file)
}

fn begin(what: &Recording, file: &Path) -> Recorder {
    let recorder = Recorder::start(1, what, file, |_, news| {
        NEWS.with_borrow_mut(|all| all.push(news));
    });
    let recorder = recorder.expect("a recording");
    wait_until("the first picture", || {
        let news = NEWS.take();
        assert!(!news.iter().any(|news| matches!(news, News::Ended(_))));
        !news.is_empty()
    });
    recorder
}

fn end(recorder: &Recorder) {
    recorder.stop();
    wait_until("the end of the video", || {
        NEWS.take().iter().any(|news| match news {
            News::Ended(None) => true,
            News::Ended(Some(reason)) => panic!("{reason}"),
            News::Started => false,
        })
    });
}

/// Trims a longer video, in which the pointer moves.
fn trims(what: &Recording, file: &Path) {
    let _ = std::fs::remove_file(file);
    // The one before has to be gone completely.
    wait(Duration::from_secs(1));
    let recorder = begin(what, file);
    for step in 0..160 {
        let (x, y) = (what.left + f64::from(step), what.top + what.height / 2.0);
        let _ = CGWarpMouseCursorPosition(CGPoint { x, y });
        wait(Duration::from_millis(50));
    }
    end(&recorder);
    let (new, length) = cut(file);
    let url = NSURL::fileURLWithPath(&NSString::from_str(new.to_str().unwrap()));
    // SAFETY: a valid object.
    #[allow(deprecated)] // As in `pictures`.
    let time = unsafe { AVAsset::assetWithURL(&url).duration().seconds() };
    assert!((time - length).abs() < 0.05, "{time} s instead of {length}");
    let green = pictures(&new).pop().expect("a picture");
    let old = pictures(file).pop().expect("a picture");
    assert_eq!((green.width, green.height), (old.width, old.height));
    println!("ok: macOS plays a video that was trimmed to {length:.1} s");
}

#[allow(deprecated)] // The newer calls answer later, and nobody else waits here.
fn pictures(file: &Path) -> Vec<Frame> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str().unwrap()));
    // SAFETY: valid objects, and the types are the ones that Apple documents.
    unsafe {
        let asset = AVAsset::assetWithURL(&url);
        let maker = AVAssetImageGenerator::initWithAsset(AVAssetImageGenerator::alloc(), &asset);
        maker.setRequestedTimeToleranceBefore(kCMTimeZero);
        let times = [kCMTimeZero, CMTime::new(5, 10)];
        times
            .into_iter()
            .map(|time| {
                let image = maker.copyCGImageAtTime_actualTime_error(time, std::ptr::null_mut());
                read(&image.expect("a picture"))
            })
            .collect()
    }
}

fn read(image: &CGImage) -> Frame {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let mut pixels = vec![[0u8; 4]; width * height];
    // SAFETY: the memory has room for this many pixels, and lives longer than the context.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
        let context = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            space.as_deref(),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
        .unwrap();
        let all = NSRect::new(
            NSPoint::ZERO,
            objc2_foundation::NSSize::new(width as f64, height as f64),
        );
        CGContext::draw_image(Some(&context), all, Some(image));
    }
    Frame {
        width,
        height,
        pixels,
    }
}

/// Goes back to where it was.
struct Pointer(CGPoint);

impl Pointer {
    fn put_away(y: f64) -> Self {
        let before = CGEvent::location(CGEvent::new(None).as_deref());
        let _ = CGWarpMouseCursorPosition(CGPoint { x: 60.0, y });
        Self(before)
    }
}

impl Drop for Pointer {
    fn drop(&mut self) {
        let _ = CGWarpMouseCursorPosition(self.0);
    }
}

/// A window over the whole display.
struct Green(Retained<NSPanel>);

impl Green {
    fn cover(mtm: MainThreadMarker, all: NSRect) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            all,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: Rust owns the panel, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        // Over the menu bar.
        panel.setLevel(NSStatusWindowLevel);
        panel.setHidesOnDeactivate(false);
        let [r, g, b] = GREEN.map(|part| f64::from(part) / 255.0);
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
        panel.setBackgroundColor(Some(&color));
        panel.orderFrontRegardless();
        Self(panel)
    }
}

impl Green {
    /// An empty layer over this area.
    fn page_layer(&self, what: &Recording, scale: f64) -> Retained<CALayer> {
        let view = self.0.contentView().unwrap();
        view.setWantsLayer(true);
        let layer = CALayer::new();
        layer.setContentsScale(scale);
        // AppKit counts from the bottom.
        let bottom = view.frame().size.height - what.top - what.height;
        layer.setFrame(NSRect::new(
            NSPoint::new(what.left, bottom),
            NSSize::new(what.width, what.height),
        ));
        view.layer().unwrap().addSublayer(&layer);
        layer
    }
}

/// A part of the page.
fn page_image((width, height): (u32, u32), place: usize) -> CFRetained<CGImage> {
    let (width, height) = (width as usize, height as usize);
    let mut pixels: Vec<[u8; 4]> = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = scroll::page(x, y + place);
            pixels.push([r, g, b, 255]);
        }
    }
    // SAFETY: the memory has this many pixels and lives longer than the context. The image copies it.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
        let context = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            space.as_deref(),
            CGImageAlphaInfo::NoneSkipLast.0,
        );
        CGBitmapContextCreateImage(context.as_deref()).unwrap()
    }
}

impl Drop for Green {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn wait(time: Duration) {
    let until = NSDate::dateWithTimeIntervalSinceNow(time.as_secs_f64());
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

fn wait_until(what: &str, mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "waited in vain for {what}"
        );
        wait(Duration::from_millis(20));
    }
}
