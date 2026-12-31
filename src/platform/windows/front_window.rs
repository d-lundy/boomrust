//! Moves the window in front, which belongs to another program.

use std::mem::size_of;

use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, HWND, LPARAM, RECT, WPARAM},
        Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::{
            GA_ROOT, GWL_STYLE, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowLongW,
            GetWindowRect, SMTO_ABORTIFHUNG, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE,
            SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW, SetWindowPos,
            ShowWindow, WM_NULL, WS_CAPTION, WS_MAXIMIZE, WS_THICKFRAME,
        },
    },
    core::Error,
};

use super::{capture, permission::Permission};
use crate::core::{
    selection::PointRect,
    snap::{Window, is_near},
};

/// The number of the window.
pub type Id = isize;

/// In milliseconds. A program that hangs must not hold up boomrust for longer.
const PATIENCE: u32 = 500;

/// Why this can't work here.
pub fn problem() -> Option<&'static str> {
    None
}

/// Whether the user has to allow it at all.
pub const fn needs_permission() -> bool {
    false
}

pub fn permission() -> Permission {
    Permission::Granted
}

pub fn ask() {}

pub struct Front {
    pub window: Window<Id>,
    /// The free part of each display.
    pub areas: Vec<PointRect>,
}

fn failed(error: &Error) -> String {
    if error.code() == E_ACCESSDENIED {
        "Windows lets no program move this window, because it runs as administrator"
    } else {
        "This window can't be moved"
    }
    .into()
}

fn style(window: HWND) -> u32 {
    // SAFETY: a window that is gone only leads to a zero.
    unsafe { GetWindowLongW(window, GWL_STYLE) as u32 }
}

/// With the invisible edges that the mouse can take, and without them.
fn frames(window: HWND) -> Result<(PointRect, PointRect), String> {
    let (mut whole, mut seen) = (RECT::default(), RECT::default());
    // SAFETY: Windows writes one rectangle each, and the size is right.
    unsafe {
        GetWindowRect(window, &mut whole).map_err(|error| failed(&error))?;
        let size = size_of::<RECT>() as u32;
        let to = (&raw mut seen).cast();
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, to, size).is_err() {
            seen = whole;
        }
    }
    Ok((capture::from_rect(whole), capture::from_rect(seen)))
}

/// Where a window is for the user.
#[doc(hidden)]
pub fn seen(window: HWND) -> Result<PointRect, String> {
    Ok(frames(window)?.1)
}

/// The desktop and the taskbar are windows too.
fn is_part_of_desktop(window: HWND) -> bool {
    let mut name = [0; 64];
    // SAFETY: Windows writes no more than there is room for.
    let length = unsafe { GetClassNameW(window, &mut name) };
    let name = String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)]);
    matches!(
        name.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn answers(window: HWND) -> bool {
    // SAFETY: this message does nothing, and nobody writes an answer.
    let answer = unsafe {
        SendMessageTimeoutW(
            window,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            PATIENCE,
            None,
        )
    };
    answer.0 != 0
}

pub fn find() -> Result<Front, String> {
    // SAFETY: plain values.
    let window = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) };
    if window.is_invalid() || is_part_of_desktop(window) {
        return Err("There is no window in front".into());
    }
    // Moving it would wait for the program.
    if !answers(window) {
        return Err("This program does not answer now".into());
    }
    let displays = capture::displays();
    let (whole, seen) = frames(window)?;
    let style = style(window);
    let has = |part: u32| style & part == part;
    if !has(WS_CAPTION.0) && displays.iter().any(|display| is_near(display.area, whole)) {
        return Err("A full-screen window stays where it is".into());
    }
    let areas: Vec<_> = displays.iter().map(|display| display.free).collect();
    if areas.is_empty() {
        return Err("There is no display".into());
    }
    Ok(Front {
        window: Window {
            id: window.0 as isize,
            frame: seen,
            is_sizable: has(WS_THICKFRAME.0),
            is_maximized: has(WS_MAXIMIZE.0),
        },
        areas,
    })
}

impl Front {
    fn handle(&self) -> HWND {
        HWND(self.window.id as *mut _)
    }

    /// Returns where the window really is after that.
    pub fn put(&self, target: PointRect) -> Result<PointRect, String> {
        let window = self.handle();
        if style(window) & WS_MAXIMIZE.0 != 0 {
            // SAFETY: plain values. Says whether it was visible, so there is no error to see.
            let _ = unsafe { ShowWindow(window, SW_RESTORE) };
        }
        let keep = if self.window.is_sizable {
            Default::default()
        } else {
            SWP_NOSIZE
        };
        // On a display with another scale, the window changes its size and its edges after it has arrived.
        for _ in 0..3 {
            let (whole, visible) = frames(window)?;
            let at = |to: f64, whole: f64, visible: f64| (to + whole - visible).round() as i32;
            let (x, y) = (
                at(target.x, whole.x, visible.x),
                at(target.y, whole.y, visible.y),
            );
            let (width, height) = (
                at(target.width, whole.width, visible.width),
                at(target.height, whole.height, visible.height),
            );
            let how = keep | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
            // SAFETY: plain values.
            unsafe { SetWindowPos(window, None, x, y, width, height, how) }
                .map_err(|error| failed(&error))?;
            if is_near(seen(window)?, target) {
                break;
            }
        }
        seen(window)
    }

    pub fn maximize(&self) {
        // SAFETY: plain values, as above.
        let _ = unsafe { ShowWindow(self.handle(), SW_MAXIMIZE) };
    }
}
