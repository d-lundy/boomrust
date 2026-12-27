//! Keeps a new window hidden until it has something to show.
//!
//! GPUI shows its window first and draws it after that. Until then, Windows fills it with a dark
//! color, which can be seen as a short flash.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
            Gdi::{RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow},
        },
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            CWPSTRUCT, CallNextHookEx, GWL_EXSTYLE, GetWindowLongPtrW, HC_ACTION, HHOOK,
            SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROC, WM_SHOWWINDOW, WS_EX_APPWINDOW,
        },
    },
    core::BOOL,
};

thread_local! {
    static HIDDEN: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// Hides the next window of this thread, until this is dropped.
pub struct NextWindow(Option<HHOOK>);

impl NextWindow {
    pub fn hide() -> Self {
        // SAFETY: the function below has the right form, and only this thread calls it.
        let hook =
            unsafe { SetWindowsHookExW(WH_CALLWNDPROC, Some(before), None, GetCurrentThreadId()) };
        // Without it, the window only shows a moment too early.
        Self(hook.ok())
    }

    /// Lets the window draw, and shows it. Call this only where nothing of GPUI is borrowed.
    pub fn show(self) {
        if let Some(window) = HIDDEN.get() {
            // SAFETY: Windows checks the handle. The window draws before this returns.
            let _ =
                unsafe { RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_UPDATENOW) };
        }
    }
}

impl Drop for NextWindow {
    fn drop(&mut self) {
        if let Some(hook) = self.0.take() {
            // SAFETY: the hook is from above and was not removed yet.
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
        if let Some(window) = HIDDEN.take() {
            cloak(window, false);
        }
    }
}

/// Windows treats a cloaked window like a visible one, but shows nothing of it.
fn cloak(window: HWND, on: bool) {
    let on = BOOL::from(on);
    // SAFETY: Windows checks the handle and reads one value of this size.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_CLOAK,
            (&raw const on).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Windows calls this before a window of this thread gets a message.
unsafe extern "system" fn before(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this code, Windows passes a valid message.
        let message = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        // It is about to show. Helper windows of the system don't have this style.
        if message.message == WM_SHOWWINDOW && message.wParam.0 != 0 && HIDDEN.get().is_none() {
            // SAFETY: Windows checks the handle.
            let style = unsafe { GetWindowLongPtrW(message.hwnd, GWL_EXSTYLE) };
            if style as u32 & WS_EX_APPWINDOW.0 != 0 {
                HIDDEN.set(Some(message.hwnd));
                cloak(message.hwnd, true);
            }
        }
    }
    // SAFETY: passes on what Windows gave.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use windows::{
        Win32::{
            Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, IsWindowVisible, SW_SHOWNOACTIVATE, ShowWindow,
                WS_POPUP,
            },
        },
        core::w,
    };

    use super::*;

    fn is_cloaked(window: HWND) -> bool {
        let mut cloaked = 0_u32;
        // SAFETY: Windows writes one value of this size.
        unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        }
        .unwrap();
        cloaked != 0
    }

    #[test]
    fn a_new_window_is_hidden_until_it_has_drawn() {
        let next = NextWindow::hide();
        // SAFETY: a plain window of a class that every program has.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                40,
                40,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // SAFETY: the window is from above.
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(IsWindowVisible(window).as_bool());
        }
        assert!(is_cloaked(window));
        next.show();
        assert!(!is_cloaked(window));
        // SAFETY: as before.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
