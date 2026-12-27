//! The frame around the area while it is recorded.
//!
//! Four thin windows, one for each side, so nothing lies over the area itself. Windows also leaves
//! them out of every recording, so two things keep them out of the video.

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::HMONITOR,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, SW_SHOWNA, SetWindowDisplayAffinity,
            ShowWindow, ULW_OPAQUE, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
            WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use super::{
    MainThread, capture,
    events::{instance, register_class},
    paint::{self, Canvas},
};
use crate::core::{
    geometry::Area,
    recording::{self, FRAME_COLOR, Recording, Side},
};

/// Disappears when dropped.
pub struct RecordingFrame {
    windows: Vec<HWND>,
}

impl RecordingFrame {
    /// Shows it on the display that is recorded, if that is still there.
    pub fn show(mt: MainThread, what: &Recording) -> Option<Self> {
        let monitor = HMONITOR(what.display as usize as *mut _);
        let scale = capture::display_of(monitor)?.scale;
        Self::with_scale(mt, what, scale)
    }

    /// `scale` is how much larger than usual the frame is.
    pub fn with_scale(_: MainThread, what: &Recording, scale: f64) -> Option<Self> {
        let monitor = HMONITOR(what.display as usize as *mut _);
        let all = capture::display_of(monitor)?.area;
        let origin = (all.x as i32, all.y as i32);
        let display = Area::of_size(all.width as u32, all.height as u32);
        let (left, top) = (what.left as i32, what.top as i32);
        let (width, height) = (what.pixels.0 as i32, what.pixels.1 as i32);
        let area = Area::new(left, top, left + width, top + height);
        let mut frame = Self {
            windows: Vec::new(),
        };
        for side in recording::frame(area, display, scale) {
            frame.windows.extend(window(origin, &side));
        }
        Some(frame)
    }

    /// For the tests.
    pub fn windows(&self) -> &[HWND] {
        &self.windows
    }
}

/// `None` if Windows is out of resources, which is no reason to stop.
fn window(origin: (i32, i32), side: &Side) -> Option<HWND> {
    const CLASS: PCWSTR = w!("boomrust.frame");
    let Side { area, colored } = *side;
    let (width, height) = (area.width() as i32, area.height() as i32);
    let picture = Canvas::new(width, height)?;
    let part = |part: Area| RECT {
        left: part.left - area.left,
        top: part.top - area.top,
        right: part.right - area.left,
        bottom: part.bottom - area.top,
    };
    paint::fill(picture.dc, part(area), [255; 3]);
    paint::fill(picture.dc, part(colored), FRAME_COLOR);
    register_class(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: instance(),
        lpszClassName: CLASS,
        ..Default::default()
    });
    let at = POINT {
        x: origin.0 + area.left,
        y: origin.1 + area.top,
    };
    let size = SIZE {
        cx: width,
        cy: height,
    };
    // SAFETY: the class is registered, and everything else lives longer than the calls.
    unsafe {
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            PCWSTR::null(),
            WS_POPUP,
            at.x,
            at.y,
            width,
            height,
            None,
            None,
            Some(instance()),
            None,
        )
        .ok()?;
        let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
        // Windows keeps the picture, so nothing has to draw it again.
        let _ = UpdateLayeredWindow(
            window,
            None,
            Some(&at),
            Some(&size),
            Some(picture.dc),
            Some(&POINT::default()),
            COLORREF(0),
            None,
            ULW_OPAQUE,
        );
        let _ = ShowWindow(window, SW_SHOWNA);
        Some(window)
    }
}

extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: passes on exactly what arrived.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

impl Drop for RecordingFrame {
    fn drop(&mut self) {
        for window in self.windows.drain(..) {
            // SAFETY: only this owns the window.
            let _ = unsafe { DestroyWindow(window) };
        }
    }
}
