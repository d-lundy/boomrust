//! Takes the picture of one display with GDI.
//!
//! Windows needs about three frames to hand over a large display, most of it waiting. So a thread
//! asks for the picture, while the main thread prepares the capture screen.
//!
//! Desktop duplication was slower: starting Direct3D alone took 68 ms, its first picture was
//! empty, and the driver kept 26 MB afterwards.
//!
//! Everything is in real pixels, counted from the top left of the first display. So places on
//! displays to the left of it are negative.

use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    mem::ManuallyDrop,
    thread::JoinHandle,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                BitBlt, DISPLAY_DEVICEW, DeleteObject, EnumDisplayDevicesW, EnumDisplayMonitors,
                GdiFlush, GetDC, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
                MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, ReleaseDC,
                SRCCOPY,
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, EDD_GET_DEVICE_INTERFACE_NAME,
                EnumWindows, GWL_EXSTYLE, GetClassNameW, GetCursorInfo, GetCursorPos, GetIconInfo,
                GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowRect,
                GetWindowThreadProcessId, ICONINFO, IsIconic, IsWindowVisible, LWA_ALPHA,
                WS_EX_LAYERED, WS_EX_TRANSPARENT,
            },
        },
    },
    core::{BOOL, PCWSTR},
};

use super::{
    paint::{self, Canvas},
    timing,
};
use crate::core::{
    card::Near,
    picture::Picture,
    selection::{PixelRect, PointRect},
};

/// A frozen picture of one display.
pub struct Shot {
    pub display: Display,
    /// Where the windows are, from front to back, from the display's top left.
    pub windows: Vec<PointRect>,
    /// Only for `picture`, which waits until the thread is done.
    unfinished: Canvas,
    reading: RefCell<Option<JoinHandle<bool>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub monitor: HMONITOR,
    pub area: PointRect,
    /// The part that the taskbar leaves free.
    pub free: PointRect,
    /// How much larger than usual everything should be.
    pub scale: f64,
}

impl Shot {
    /// From a picture that is there already.
    pub fn new(display: Display, picture: Canvas, windows: Vec<PointRect>) -> Self {
        Self {
            display,
            windows,
            unfinished: picture,
            reading: RefCell::default(),
        }
    }

    /// Lets a thread fill the picture. If Windows gives no thread, this one does it.
    fn fill(
        &mut self,
        work: impl Fn(&Canvas) -> Result<(), String> + Copy + Send + 'static,
    ) -> Result<(), String> {
        // SAFETY: `finish` ends the thread before anything else uses the picture or frees it.
        let lent = Lent(unsafe { self.unfinished.lend() });
        match paint::thread().spawn(move || lent.fill(work)) {
            Ok(reading) => self.reading = Some(reading).into(),
            Err(_) => work(&self.unfinished)?,
        }
        Ok(())
    }

    /// Waits for the thread. This must come before the first look at a picture, to know whether
    /// Windows gave one.
    pub fn finish(&self) -> Result<(), String> {
        let done = match self.reading.take() {
            Some(reading) => reading.join().unwrap_or(false),
            None => true,
        };
        done.then_some(()).ok_or_else(no_picture)
    }

    pub fn picture(&self) -> &Canvas {
        let _ = self.finish();
        &self.unfinished
    }

    /// A name for the display that stays the same after a restart.
    pub fn display_name(&self) -> String {
        name(self.display.monitor)
    }

    /// Where an area of the picture is on the screen.
    pub fn place_of(&self, area: PixelRect) -> PointRect {
        let place = area.to_points(1.0);
        PointRect {
            x: place.x + self.display.area.x,
            y: place.y + self.display.area.y,
            ..place
        }
    }

    /// The same for a window of another process.
    pub fn near(&self, area: PixelRect) -> Near {
        Near {
            display: self.display.monitor.0 as usize as u64,
            screen: self.display.area,
            area: self.place_of(area),
        }
    }

    pub fn pixels(&self) -> (u32, u32) {
        let picture = &self.unfinished;
        (picture.width as u32, picture.height as u32)
    }

    pub fn part(&self, area: PixelRect) -> Result<Picture, String> {
        if !area.is_inside(self.pixels()) {
            return Err("The selection could not be read.".into());
        }
        part_of(self.picture(), area)
    }
}

/// The area must be inside.
fn part_of(picture: &Canvas, area: PixelRect) -> Result<Picture, String> {
    let row = picture.width as usize * 4;
    let (left, width) = (area.x as usize * 4, area.width as usize * 4);
    let mut rgba = Vec::with_capacity(width * area.height as usize);
    let rows = picture.read().chunks_exact(row);
    for line in rows.skip(area.y as usize).take(area.height as usize) {
        for [b, g, r, _] in line[left..left + width].as_chunks::<4>().0 {
            // GDI leaves anything in the fourth byte.
            rgba.extend([*r, *g, *b, 255]);
        }
    }
    Picture::new(area.width, area.height, rgba)
}

/// A picture of any part of the desktop, without the pointer. Waits for it.
pub fn take_area(area: PointRect, (width, height): (u32, u32)) -> Result<Picture, String> {
    let picture = Canvas::new(width as i32, height as i32).ok_or_else(no_picture)?;
    read(&picture, area, false)?;
    // SAFETY: no arguments. GDI collects what a thread draws.
    let _ = unsafe { GdiFlush() };
    part_of(&picture, PixelRect::whole((width, height)))
}

impl Drop for Shot {
    fn drop(&mut self) {
        // The thread must not write into pictures that are gone.
        let _ = self.finish();
    }
}

fn no_picture() -> String {
    "Windows returned no picture.".into()
}

pub fn from_rect(rect: RECT) -> PointRect {
    PointRect {
        x: rect.left.into(),
        y: rect.top.into(),
        width: (rect.right - rect.left).into(),
        height: (rect.bottom - rect.top).into(),
    }
}

pub fn pointer() -> (i32, i32) {
    let mut at = POINT::default();
    // SAFETY: Windows writes one point.
    let _ = unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

pub fn display_of(monitor: HMONITOR) -> Option<Display> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: the structure knows its size.
    unsafe {
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    Some(Display {
        monitor,
        area: from_rect(info.rcMonitor),
        free: from_rect(info.rcWork),
        scale: f64::from(dpi) / 96.0,
    })
}

pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, and nothing else uses it during the call.
        let list = unsafe { &mut *(list.0 as *mut Vec<Display>) };
        list.extend(display_of(monitor));
        true.into()
    }
    let mut list: Vec<Display> = Vec::new();
    // SAFETY: the vector lives longer than the call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    list
}

/// The display at a point, or the one that is closest.
fn display_at((x, y): (i32, i32)) -> Option<Display> {
    // SAFETY: plain values.
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    display_of(monitor)
}

pub fn under_pointer() -> Display {
    display_at(pointer()).unwrap_or_else(|| {
        // SAFETY: plain values. There is always a first display.
        let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        Display {
            monitor,
            area: PointRect::default(),
            free: PointRect::default(),
            scale: 1.0,
        }
    })
}

/// Where the icon is that was just clicked, as a place at the edge of the taskbar.
pub fn near_icon(at: (i32, i32)) -> Option<Near> {
    let display = display_at(at)?;
    Some(Near {
        display: display.monitor.0 as usize as u64,
        screen: display.area,
        area: taskbar_at((at.0.into(), at.1.into()), display.area, display.free),
    })
}

/// From one edge of the taskbar to the other, or only the point if it is not in the taskbar.
fn taskbar_at((x, y): (f64, f64), all: PointRect, free: PointRect) -> PointRect {
    let (right, bottom) = (free.x + free.width, free.y + free.height);
    let (x, width) = match x {
        _ if x < free.x => (all.x, free.x - all.x),
        _ if x >= right => (right, all.x + all.width - right),
        _ => (x, 0.0),
    };
    let (y, height) = match y {
        _ if y < free.y => (all.y, free.y - all.y),
        _ if y >= bottom => (bottom, all.y + all.height - bottom),
        _ => (y, 0.0),
    };
    PointRect {
        x,
        y,
        width,
        height,
    }
}

/// The display that holds the middle of a window.
pub fn display_with(window: PointRect) -> Display {
    let middle = (
        (window.x + window.width / 2.0) as i32,
        (window.y + window.height / 2.0) as i32,
    );
    display_at(middle).unwrap_or_else(under_pointer)
}

fn name(monitor: HMONITOR) -> String {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: both structures know their size, and the name ends with a zero.
    unsafe {
        let _ = GetMonitorInfoW(monitor, (&raw mut info).cast());
        let _ = EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        );
    }
    // The long name says which display it is and where it is plugged in.
    let mut short = DefaultHasher::new();
    device.DeviceID.hash(&mut short);
    format!("{:016x}", short.finish())
}

/// Captures the display under the pointer. The picture comes a little later, see `Shot::finish`.
pub fn take(with_pointer: bool) -> Result<Shot, String> {
    let display = display_at(pointer()).ok_or("No display was found.")?;
    let area = display.area;
    let picture = Canvas::new(area.width as i32, area.height as i32).ok_or_else(no_picture)?;
    let mut shot = Shot::new(display, picture, Vec::new());
    shot.fill(move |picture| read(picture, area, with_pointer))?;
    shot.windows = windows_on(area);
    timing::mark("windows listed");
    Ok(shot)
}

/// A picture that the thread fills.
struct Lent(ManuallyDrop<Canvas>);

// SAFETY: GDI lets every thread of a process draw, if only one does so at a time. The main thread
// made the picture and lives longer.
unsafe impl Send for Lent {}

impl Lent {
    fn fill(self, work: impl Fn(&Canvas) -> Result<(), String>) -> bool {
        let done = work(&self.0).is_ok();
        // GDI collects what a thread draws, and only the same thread can finish it.
        // SAFETY: no arguments.
        let _ = unsafe { GdiFlush() };
        done
    }
}

fn read(picture: &Canvas, area: PointRect, with_pointer: bool) -> Result<(), String> {
    // SAFETY: the screen's drawing context is given back.
    unsafe {
        let screen = GetDC(None);
        let done = BitBlt(
            picture.dc,
            0,
            0,
            picture.width,
            picture.height,
            Some(screen),
            area.x as i32,
            area.y as i32,
            SRCCOPY,
        );
        ReleaseDC(None, screen);
        done.map_err(|_| no_picture())?;
    }
    if with_pointer {
        draw_pointer(picture, area);
    }
    Ok(())
}

fn draw_pointer(picture: &Canvas, area: PointRect) {
    let mut now = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure knows its size. The two pictures in `icon` belong to us.
    unsafe {
        if GetCursorInfo(&mut now).is_err() || now.flags != CURSOR_SHOWING {
            return;
        }
        let mut icon = ICONINFO::default();
        if GetIconInfo(now.hCursor.into(), &mut icon).is_err() {
            return;
        }
        let x = now.ptScreenPos.x - icon.xHotspot as i32 - area.x as i32;
        let y = now.ptScreenPos.y - icon.yHotspot as i32 - area.y as i32;
        let _ = DrawIconEx(
            picture.dc,
            x,
            y,
            now.hCursor.into(),
            0,
            0,
            0,
            None,
            DI_NORMAL,
        );
        for part in [icon.hbmMask, icon.hbmColor] {
            if !part.is_invalid() {
                let _ = DeleteObject(part.into());
            }
        }
    }
}

/// Lists what can be clicked as a window on a display, from front to back. Only places are
/// read, never titles.
fn windows_on(display: PointRect) -> Vec<PointRect> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, and nothing else uses it during the call.
        let list = unsafe { &mut *(list.0 as *mut Vec<PointRect>) };
        list.extend(place_of_window(window));
        true.into()
    }
    let mut list: Vec<PointRect> = Vec::new();
    // SAFETY: the vector lives longer than the call.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    let right = display.x + display.width;
    let bottom = display.y + display.height;
    list.retain(|rect| {
        rect.x < right
            && rect.y < bottom
            && rect.x + rect.width > display.x
            && rect.y + rect.height > display.y
    });
    for rect in &mut list {
        rect.x -= display.x;
        rect.y -= display.y;
    }
    list
}

fn place_of_window(window: HWND) -> Option<PointRect> {
    // SAFETY: Windows checks the handle, and every buffer is as long as it says.
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return None;
        }
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == std::process::id() {
            return None;
        }
        // Apps that sleep, and windows on other desktops.
        let mut cloaked = 0u32;
        let known =
            DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok();
        if known && cloaked != 0 {
            return None;
        }
        // Clicks go through such a window, so people don't know that it is there.
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        if style & WS_EX_TRANSPARENT.0 != 0 {
            return None;
        }
        if style & WS_EX_LAYERED.0 != 0 {
            let (mut opacity, mut flags) = (255, Default::default());
            let known =
                GetLayeredWindowAttributes(window, None, Some(&mut opacity), Some(&mut flags));
            if known.is_ok() && flags & LWA_ALPHA == LWA_ALPHA && opacity == 0 {
                return None;
            }
        }
        let mut class = [0u16; 32];
        let length = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        // The desktop. A click on it takes the whole screen.
        if matches!(class.as_str(), "Progman" | "WorkerW") {
            return None;
        }
        // Without the wide edges that nobody sees.
        let mut rect = RECT::default();
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
        .or_else(|_| GetWindowRect(window, &mut rect))
        .ok()?;
        let rect = from_rect(rect);
        (rect.width >= 1.0 && rect.height >= 1.0).then_some(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taskbar_ends_where_windows_begin() {
        let rect = |x, y, width, height| PointRect {
            x,
            y,
            width,
            height,
        };
        let all = rect(0.0, 0.0, 1920.0, 1080.0);
        let free = rect(0.0, 0.0, 1920.0, 1032.0);
        let bar = taskbar_at((1700.0, 1050.0), all, free);
        assert_eq!(bar, rect(1700.0, 1032.0, 0.0, 48.0));
        // The icons that do not fit are in a window above it.
        let point = taskbar_at((1700.0, 900.0), all, free);
        assert_eq!(point, rect(1700.0, 900.0, 0.0, 0.0));
        let free = rect(60.0, 0.0, 1860.0, 1080.0);
        let bar = taskbar_at((20.0, 1000.0), all, free);
        assert_eq!(bar, rect(0.0, 1000.0, 60.0, 0.0));
    }

    #[test]
    fn a_part_has_the_right_pixels_and_place() {
        let mut picture = Canvas::new(3, 2).unwrap();
        for (n, byte) in picture.bytes().iter_mut().enumerate() {
            *byte = n as u8;
        }
        let display = Display {
            monitor: HMONITOR::default(),
            area: PointRect {
                x: -1920.0,
                y: -200.0,
                width: 3.0,
                height: 2.0,
            },
            free: PointRect::default(),
            scale: 1.5,
        };
        let shot = Shot::new(display, picture, Vec::new());
        let area = PixelRect {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };
        let part = shot.part(area).unwrap();
        assert_eq!(part.rgba(), [18, 17, 16, 255, 22, 21, 20, 255]);
        let place = shot.place_of(area);
        assert_eq!((place.x, place.y), (-1919.0, -199.0));
        assert!(shot.part(PixelRect { x: 2, ..area }).is_err());
    }

    #[test]
    fn the_display_under_the_pointer_is_known() {
        let display = under_pointer();
        assert!(display.area.width >= 640.0 && display.scale >= 1.0);
        assert_eq!(name(display.monitor), name(display.monitor));
    }

    #[test]
    fn a_picture_is_filled_with_and_without_a_thread() {
        for refused in [false, true] {
            paint::tests::REFUSED.set(refused);
            let mut shot = Shot::new(under_pointer(), Canvas::new(40, 30).unwrap(), Vec::new());
            let draw = |picture: &Canvas| {
                // Many small ones, which GDI collects.
                for x in 0..40 {
                    let line = RECT {
                        left: x,
                        top: 0,
                        right: x + 1,
                        bottom: 30,
                    };
                    paint::fill(picture.dc, line, [1, 2, 3]);
                }
                Ok(())
            };
            shot.fill(draw).unwrap();
            assert_eq!(shot.reading.borrow().is_none(), refused);
            let whole = PixelRect {
                x: 0,
                y: 0,
                width: 40,
                height: 30,
            };
            let part = shot.part(whole).unwrap();
            assert!(part.rgba().chunks(4).all(|pixel| pixel == [1, 2, 3, 255]));

            let mut shot = Shot::new(under_pointer(), Canvas::new(4, 3).unwrap(), Vec::new());
            let started = shot.fill(|_| Err(no_picture()));
            assert_eq!(started.and_then(|()| shot.finish()), Err(no_picture()));
        }
        paint::tests::REFUSED.set(false);
    }

    #[test]
    fn a_picture_that_is_not_ready_is_waited_for() {
        let display = under_pointer();
        let mut shot = Shot::new(display, Canvas::new(40, 30).unwrap(), Vec::new());
        // SAFETY: as in `take`.
        let lent = Lent(unsafe { shot.unfinished.lend() });
        let slow = move || {
            let mut lent = lent;
            std::thread::sleep(std::time::Duration::from_millis(50));
            lent.0.bytes().fill(9);
            true
        };
        shot.reading = Some(std::thread::spawn(slow)).into();
        assert_eq!(shot.pixels(), (40, 30), "this does not wait");
        assert!(shot.picture().read().iter().all(|byte| *byte == 9));
    }

    #[test]
    fn a_picture_that_never_came_is_an_error() {
        let display = under_pointer();
        let mut shot = Shot::new(display, Canvas::new(4, 3).unwrap(), Vec::new());
        shot.reading = Some(std::thread::spawn(|| false)).into();
        assert_eq!(shot.finish(), Err(no_picture()));
    }
}
