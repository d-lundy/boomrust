//! Takes the picture of one display with ScreenCaptureKit.

use std::{cell::RefCell, ptr::NonNull, sync::mpsc, time::Duration};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSEvent, NSScreen,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDisplayModelNumber, CGDisplaySerialNumber,
    CGDisplayVendorNumber, CGImage, CGImageAlphaInfo, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGColorSpaceSRGB, kCGNullWindowID,
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::{
    NSArray, NSError, NSNotification, NSNotificationCenter, NSNumber, NSPoint, NSPointInRect,
    NSRect, NSSize, ns_string,
};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};

use super::{timing, tray::Place};
use crate::core::{
    card::Near,
    picture::Picture,
    recording::Recording,
    selection::{PixelRect, PointRect},
};

/// A frozen picture of one display.
pub struct Shot {
    /// The number macOS gave the display.
    pub display: u32,
    pub image: CFRetained<CGImage>,
    /// Where the display is, in AppKit's coordinates (origin at the bottom left).
    pub frame: NSRect,
    /// Picture pixels per screen point.
    pub scale: f64,
    /// Where the windows are, from front to back, in points from the display's top left.
    pub windows: Vec<PointRect>,
}

impl Shot {
    /// A name for the display that stays the same after a restart. The number does not.
    pub fn display_name(&self) -> String {
        format!(
            "{}-{}-{}",
            CGDisplayVendorNumber(self.display),
            CGDisplayModelNumber(self.display),
            CGDisplaySerialNumber(self.display)
        )
    }

    /// Where an area of the picture is on the screen, in AppKit's coordinates.
    pub fn place_of(&self, area: PixelRect) -> NSRect {
        let points = area.to_points(self.scale);
        let top = self.frame.origin.y + self.frame.size.height;
        NSRect::new(
            NSPoint::new(
                self.frame.origin.x + points.x,
                top - points.y - points.height,
            ),
            NSSize::new(points.width, points.height),
        )
    }

    /// The same for a window of another process.
    pub fn near(&self, area: PixelRect) -> Near {
        let size = self.frame.size;
        Near {
            display: self.display.into(),
            screen: PointRect {
                x: 0.0,
                y: 0.0,
                width: size.width,
                height: size.height,
            },
            area: area.to_points(self.scale),
        }
    }

    pub fn pixels(&self) -> (u32, u32) {
        let image = Some(&*self.image);
        (CGImage::width(image) as u32, CGImage::height(image) as u32)
    }

    /// Part of the picture, converted from the display's colors to sRGB, which is what
    /// other apps expect.
    pub fn part(&self, area: PixelRect) -> Result<Picture, String> {
        read_part(&self.image, area)
    }
}

/// A whole picture of macOS.
pub fn read(image: &CGImage) -> Result<Picture, String> {
    let area = PixelRect {
        x: 0,
        y: 0,
        width: CGImage::width(Some(image)) as u32,
        height: CGImage::height(Some(image)) as u32,
    };
    read_part(image, area)
}

fn read_part(image: &CGImage, area: PixelRect) -> Result<Picture, String> {
    // CoreGraphics keeps a copy of the last image it converted. In strips that copy is small.
    const STRIP: usize = 64;
    let failed = || "The selection could not be read.".to_string();
    let row = area.width as usize * 4;
    let mut rgba = vec![0u8; row * area.height as usize];
    for (n, strip) in rgba.chunks_mut(row * STRIP).enumerate() {
        autoreleasepool(|_| {
            let height = strip.len() / row;
            let size = CGSize {
                width: f64::from(area.width),
                height: height as f64,
            };
            let origin = CGPoint {
                x: f64::from(area.x),
                y: f64::from(area.y) + (n * STRIP) as f64,
            };
            let part = CGImage::with_image_in_rect(Some(image), CGRect { origin, size })?;
            // SAFETY: `strip` has exactly the size described here and outlives the context.
            let context = unsafe {
                CGBitmapContextCreate(
                    strip.as_mut_ptr().cast(),
                    area.width as usize,
                    height,
                    8,
                    row,
                    CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).as_deref(),
                    CGImageAlphaInfo::PremultipliedLast.0,
                )
            }?;
            let origin = CGPoint { x: 0.0, y: 0.0 };
            CGContext::draw_image(Some(&context), CGRect { origin, size }, Some(&part));
            Some(())
        })
        .ok_or_else(failed)?;
    }
    Picture::new(area.width, area.height, rgba)
}

/// Takes an object of macOS to another thread. Only for objects that never change: images,
/// and ScreenCaptureKit's displays.
struct Constant<T>(T);
// SAFETY: see above. Reading and releasing such objects is safe on every thread.
unsafe impl<T> Send for Constant<T> {}

impl<T> Constant<T> {
    /// A method, because a closure that uses the field directly would capture only the field.
    fn get(self) -> T {
        self.0
    }
}

struct Screen {
    id: u32,
    /// In AppKit's coordinates.
    frame: NSRect,
    /// In ScreenCaptureKit's coordinates.
    area: CGRect,
    pixels: (usize, usize),
}

fn number_of(screen: &NSScreen) -> Option<u32> {
    let description = screen.deviceDescription();
    let number = description.objectForKey(ns_string!("NSScreenNumber"))?;
    Some(number.downcast_ref::<NSNumber>()?.as_u32())
}

/// Where a display is, in AppKit's coordinates.
pub fn frame_of(mtm: MainThreadMarker, display: u32) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    let mut screens = screens.iter();
    let screen = screens.find(|screen| number_of(screen) == Some(display))?;
    Some(screen.frame())
}

fn screen_under_pointer(mtm: MainThreadMarker) -> Option<Screen> {
    let screens = NSScreen::screens(mtm);
    let pointer = NSEvent::mouseLocation();
    // The first screen holds the origin of both coordinate systems.
    let primary = screens.firstObject()?;
    let screen = screens
        .iter()
        .find(|screen| NSPointInRect(pointer, screen.frame()))
        .unwrap_or_else(|| primary.clone());
    let frame = screen.frame();
    let scale = screen.backingScaleFactor();
    Some(Screen {
        id: number_of(&screen)?,
        frame,
        area: from_top_left(frame, primary.frame().size.height),
        pixels: (
            (frame.size.width * scale).round() as usize,
            (frame.size.height * scale).round() as usize,
        ),
    })
}

/// Where the icon is that was just clicked.
pub fn near_icon(mtm: MainThreadMarker, place: Place) -> Option<Near> {
    let screen = screen_under_pointer(mtm)?;
    let scale = screen.pixels.0 as f64 / screen.frame.size.width.max(1.0);
    let corner = screen.area.origin;
    Some(Near {
        display: screen.id.into(),
        screen: PointRect {
            x: 0.0,
            y: 0.0,
            width: screen.area.size.width,
            height: screen.area.size.height,
        },
        area: PointRect {
            x: place.left / scale - corner.x,
            y: place.top / scale - corner.y,
            width: place.width / scale,
            height: place.height / scale,
        },
    })
}

/// The part of the screen under the pointer that is free for windows, and its scale.
pub fn screen_for_pin(mtm: MainThreadMarker) -> (NSRect, f64) {
    let pointer = NSEvent::mouseLocation();
    let screens = NSScreen::screens(mtm);
    let screen = screens
        .iter()
        .find(|screen| NSPointInRect(pointer, screen.frame()))
        .or_else(|| screens.firstObject());
    screen.map_or_else(
        || (NSRect::default(), 1.0),
        |screen| (screen.visibleFrame(), screen.backingScaleFactor()),
    )
}

/// The frame of the screen that holds the middle of a window.
pub fn screen_of(mtm: MainThreadMarker, window: NSRect) -> NSRect {
    let screens = NSScreen::screens(mtm);
    let screen = screens
        .iter()
        .find(|screen| NSPointInRect(window.mid(), screen.frame()));
    screen.map_or_else(|| frame_under_pointer(mtm), |screen| screen.frame())
}

pub fn frame_under_pointer(mtm: MainThreadMarker) -> NSRect {
    screen_under_pointer(mtm).map_or_else(NSRect::default, |screen| screen.frame)
}

thread_local! {
    /// The displays that ScreenCaptureKit knows. Asking for them takes 30 ms, so the main
    /// thread keeps the list until macOS says that the displays changed.
    static DISPLAYS: RefCell<Vec<Retained<SCDisplay>>> = const { RefCell::new(Vec::new()) };
}

pub fn known_display(id: u32) -> Option<Retained<SCDisplay>> {
    DISPLAYS.with_borrow(|displays| {
        // SAFETY: reading a property of a valid object.
        let mut displays = displays.iter();
        displays
            .find(|display| unsafe { display.displayID() } == id)
            .cloned()
    })
}

/// Fills `DISPLAYS`, then calls `then` on the main thread.
pub fn list_displays(then: impl Fn(MainThreadMarker) + Clone + Send + 'static) {
    let handler = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
        // SAFETY: ScreenCaptureKit passes a valid object or null.
        let displays = unsafe { content.as_ref().map(|content| content.displays()) };
        let displays = Constant(displays.map(|list| list.to_vec()).unwrap_or_default());
        let then = then.clone();
        on_main(move |mtm| {
            DISPLAYS.set(displays.get());
            then(mtm);
        });
    });
    // SAFETY: the block matches the documented signature and owns everything it uses.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &handler);
    }
}

/// Asks macOS for a display, in a process that has no main loop.
pub fn find_display(id: u32, longest: Duration) -> Result<Retained<SCDisplay>, String> {
    let (sender, answer) = mpsc::channel();
    let handler = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
        // SAFETY: ScreenCaptureKit passes a valid object or null.
        let displays = unsafe { content.as_ref().map(|content| content.displays()) };
        let mut displays = displays.map(|list| list.to_vec()).unwrap_or_default();
        // SAFETY: reading a property of a valid object.
        displays.retain(|display| unsafe { display.displayID() } == id);
        let _ = sender.send(displays.pop().map(Constant));
    });
    // SAFETY: the block matches the documented signature and owns everything it uses.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, true, &handler);
    }
    let display = answer.recv_timeout(longest).ok().flatten();
    let display = display.ok_or("macOS did not give access to this display.")?;
    Ok(display.get())
}

/// Takes a picture of a part of a display. `done` runs on a thread of macOS.
pub fn take_area(
    display: &SCDisplay,
    what: &Recording,
    done: impl Fn(Result<Picture, String>) + 'static,
) {
    let area = CGRect {
        origin: CGPoint {
            x: what.left,
            y: what.top,
        },
        size: CGSize {
            width: what.width,
            height: what.height,
        },
    };
    let pixels = (what.pixels.0 as usize, what.pixels.1 as usize);
    take_part(display, Some(area), pixels, false, move |image| {
        done(image.and_then(|image| read(&image.get())));
    });
}

fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        work(MainThreadMarker::new().expect("the main queue runs on the main thread"));
    });
}

/// The first list of windows and the first picture take about 100 ms longer than later ones.
/// So this takes a picture of 16 x 16 pixels, and drops it, while the user is not waiting.
///
/// `changed` runs whenever the displays have changed, until the result is dropped.
pub fn prepare(mtm: MainThreadMarker, changed: fn()) -> Option<Prepared> {
    if !super::permission::granted() {
        return None;
    }
    windows_on(CGRect::default());
    list_displays(|_| {
        if let Some(display) = DISPLAYS.with_borrow(|displays| displays.first().cloned()) {
            take(&display, (16, 16), false, drop);
        }
    });

    let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
        DISPLAYS.take();
        list_displays(|_| ());
        changed();
    });
    // SAFETY: the block matches the documented signature, and AppKit sends this on the main
    // thread.
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            Some(&NSApplication::sharedApplication(mtm)),
            None,
            &changed,
        )
    };
    Some(Prepared { observer })
}

/// While this exists, captures start fast.
pub struct Prepared {
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        // SAFETY: the center itself has made this observer.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(self.observer.as_ref());
        }
        DISPLAYS.take();
    }
}

/// The next capture asks macOS for a new list.
pub fn forget_displays() {
    DISPLAYS.take();
}

type Taken = Result<Constant<CFRetained<CGImage>>, String>;

/// Takes a picture of a display. `done` runs on a thread of macOS.
///
/// `captureImageInRect` would be simpler and 20 ms faster, but in macOS 27.3 it never frees
/// its copy of the screen. That is 28 MB for each capture of a 5120 x 1440 display, and
/// Activity Monitor does not count it as boomrust's.
fn take(
    display: &SCDisplay,
    pixels: (usize, usize),
    with_pointer: bool,
    done: impl Fn(Taken) + 'static,
) {
    take_part(display, None, pixels, with_pointer, done);
}

fn take_part(
    display: &SCDisplay,
    area: Option<CGRect>,
    (width, height): (usize, usize),
    with_pointer: bool,
    done: impl Fn(Taken) + 'static,
) {
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        // SAFETY: ScreenCaptureKit passes valid objects or null.
        let image = NonNull::new(image).map(|image| Constant(unsafe { CFRetained::retain(image) }));
        done(image.ok_or_else(|| {
            unsafe { error.as_ref() }
                .map(|error| error.localizedDescription().to_string())
                .unwrap_or_else(|| "macOS returned no picture.".into())
        }));
    });
    // SAFETY: the block matches the documented signature and owns everything it uses.
    unsafe {
        let filter = SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::new(),
        );
        let options = SCStreamConfiguration::new();
        options.setWidth(width);
        options.setHeight(height);
        options.setShowsCursor(with_pointer);
        if let Some(area) = area {
            options.setSourceRect(area);
        }
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &options,
            Some(&handler),
        );
    }
}

/// Captures the display under the pointer and calls `done` on the main thread.
pub fn display_under_pointer(
    mtm: MainThreadMarker,
    with_pointer: bool,
    done: impl Fn(MainThreadMarker, Result<Shot, String>) + Copy + Send + 'static,
) {
    let Some(Screen {
        id,
        frame,
        area,
        pixels,
    }) = screen_under_pointer(mtm)
    else {
        return done(mtm, Err("No display was found.".into()));
    };
    let windows = windows_on(area);
    timing::mark("windows listed");

    let capture = move |mtm| {
        let Some(display) = known_display(id) else {
            return done(
                mtm,
                Err("macOS did not give access to this display.".into()),
            );
        };
        let windows = windows.clone();
        take(&display, pixels, with_pointer, move |image| {
            timing::mark("picture");
            let windows = windows.clone();
            on_main(move |mtm| {
                if image.is_err() {
                    // Perhaps the list was old. The next capture asks for a new one.
                    DISPLAYS.take();
                }
                done(
                    mtm,
                    image.map(|image| shot(id, image.get(), frame, windows)),
                );
            });
        });
    };
    if known_display(id).is_some() {
        capture(mtm);
    } else {
        list_displays(capture);
    }
}

fn shot(display: u32, image: CFRetained<CGImage>, frame: NSRect, windows: Vec<PointRect>) -> Shot {
    let scale = CGImage::width(Some(&image)) as f64 / frame.size.width;
    Shot {
        display,
        image,
        frame,
        scale,
        windows,
    }
}

/// Lists ordinary windows on a display, from front to back. Only their places are read,
/// never their titles.
fn windows_on(display: CGRect) -> Vec<PointRect> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };
    // SAFETY: the list holds dictionaries with string keys, as documented.
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
        unsafe { CFRetained::cast_unchecked(list) };
    let own_process = i64::from(std::process::id());
    list.iter()
        .filter_map(|window| {
            // SAFETY: these keys are constants of the system.
            let (layer, alpha, owner, bounds) = unsafe {
                (
                    window.get(kCGWindowLayer)?,
                    window.get(kCGWindowAlpha)?,
                    window.get(kCGWindowOwnerPID)?,
                    window.get(kCGWindowBounds)?,
                )
            };
            // Layer 0 holds ordinary windows. Menus, the Dock and overlays are elsewhere.
            if layer.downcast_ref::<CFNumber>()?.as_i64()? != 0
                || alpha.downcast_ref::<CFNumber>()?.as_f64()? <= 0.0
                || owner.downcast_ref::<CFNumber>()?.as_i64()? == own_process
            {
                return None;
            }
            let mut rect = CGRect::default();
            // SAFETY: `rect` is valid for the call.
            unsafe {
                CGRectMakeWithDictionaryRepresentation(
                    Some(bounds.downcast_ref::<CFDictionary>()?),
                    &mut rect,
                )
            }
            .then_some(())?;
            let rect = PointRect {
                x: rect.origin.x - display.origin.x,
                y: rect.origin.y - display.origin.y,
                width: rect.size.width,
                height: rect.size.height,
            };
            let visible = rect.x < display.size.width
                && rect.y < display.size.height
                && rect.x + rect.width > 0.0
                && rect.y + rect.height > 0.0;
            visible.then_some(rect)
        })
        .collect()
}

/// AppKit counts up from the bottom left, ScreenCaptureKit down from the top left.
fn from_top_left(frame: NSRect, primary_height: f64) -> CGRect {
    CGRect {
        origin: CGPoint {
            x: frame.origin.x,
            y: primary_height - frame.origin.y - frame.size.height,
        },
        size: CGSize {
            width: frame.size.width,
            height: frame.size.height,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_above_and_below_the_primary_one_are_flipped() {
        let frame = |x, y, width, height| NSRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        assert_eq!(
            from_top_left(frame(0.0, 0.0, 5120.0, 1440.0), 1440.0)
                .origin
                .y,
            0.0
        );
        assert_eq!(
            from_top_left(frame(0.0, 1440.0, 1920.0, 1080.0), 1440.0)
                .origin
                .y,
            -1080.0
        );
        assert_eq!(
            from_top_left(frame(-1512.0, -982.0, 1512.0, 982.0), 1440.0)
                .origin
                .y,
            1440.0
        );
    }
}
