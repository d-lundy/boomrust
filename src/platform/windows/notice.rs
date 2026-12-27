//! A short text that floats over everything: the countdown, and "Copied".

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, SIZE},
        Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HMONITOR},
        UI::{
            Accessibility::NotifyWinEvent,
            WindowsAndMessaging::{
                CHILDID_SELF, CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_SYSTEM_ALERT,
                OBJID_WINDOW, SW_SHOWNA, SetWindowDisplayAffinity, ShowWindow, ULW_ALPHA,
                UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{
    MainThread,
    capture::{self, Display},
    events::{instance, register_class},
    paint::{self, Font, LETTERS, Shape},
    system::wide,
};

use crate::core::{
    geometry::Area,
    recording::{self, Recording},
};

/// For sentences.
const SMALL: f64 = 15.0;

/// Disappears when dropped.
pub struct Notice {
    window: HWND,
}

impl Notice {
    /// Shows `text` near the bottom of a display. `None` if Windows is out of resources, which is
    /// no reason to stop.
    pub fn show(_: MainThread, display: Display, text: &str, letters: f64) -> Option<Self> {
        let area = display.area;
        Self::new(display, text, letters, |(width, height)| {
            Some(POINT {
                x: (area.x + (area.width - f64::from(width)) / 2.0) as i32,
                y: (area.y + area.height * 0.85) as i32 - height,
            })
        })
    }

    /// Shows `text` next to an area. `None` if there is no room.
    pub fn beside(_: MainThread, what: &Recording, text: &str) -> Option<Self> {
        const GAP: f64 = 12.0;
        let display = capture::display_of(HMONITOR(what.display as usize as *mut _))?;
        let all = display.area;
        let inside = Area::of_size(all.width as u32, all.height as u32);
        let gap = (GAP * display.scale) as i32;
        Self::new(display, text, SMALL, |size| {
            let place = recording::beside(what.points(), inside, size, gap)?;
            Some(POINT {
                x: all.x as i32 + place.left,
                y: all.y as i32 + place.top,
            })
        })
    }

    /// Shows `text` near the bottom of the display that has the area.
    pub fn on_display(mt: MainThread, what: &Recording, text: &str) -> Option<Self> {
        let display = capture::display_of(HMONITOR(what.display as usize as *mut _))?;
        Self::show(mt, display, text, SMALL)
    }

    fn new(
        display: Display,
        text: &str,
        letters: f64,
        place: impl FnOnce((i32, i32)) -> Option<POINT>,
    ) -> Option<Self> {
        const CLASS: PCWSTR = w!("boomrust.notice");
        const SIDE: f64 = 24.0;
        const TOP: f64 = 14.0;
        let scale = display.scale;
        let font = Font::new(LETTERS, letters * scale, 600);
        let (width, height) = font.measure(text);
        let width = width + (SIDE * 2.0 * scale) as i32;
        let height = height + (TOP * 2.0 * scale) as i32;
        let look = Shape {
            corner: (16.0 * scale) as f32,
            fill: ([0; 3], 0.75),
            line: None,
        };
        let mut picture = paint::shape(width, height, look)?;
        paint::write_over(&mut picture, &font, text)?;

        let at = place((width, height))?;
        register_class(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let title = wide(text);
        // SAFETY: the class is registered, and everything else lives longer than the calls.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                CLASS,
                PCWSTR(title.as_ptr()),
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
            let notice = Self { window };
            // A recording that starts now should not show it.
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            let how = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            UpdateLayeredWindow(
                window,
                None,
                Some(&at),
                Some(&size),
                Some(picture.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&how),
                ULW_ALPHA,
            )
            .ok()?;
            let _ = ShowWindow(window, SW_SHOWNA);
            // Screen readers read its title aloud.
            NotifyWinEvent(
                EVENT_SYSTEM_ALERT,
                window,
                OBJID_WINDOW.0,
                CHILDID_SELF as i32,
            );
            Some(notice)
        }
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

impl Drop for Notice {
    fn drop(&mut self) {
        // SAFETY: made on this thread, which is the main one.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
