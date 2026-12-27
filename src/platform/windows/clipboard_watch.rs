//! Hears from Windows that something was copied.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE,
            WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
        },
    },
    core::{PCWSTR, w},
};

use super::{
    events::{instance, register_class},
    system::reason,
};

thread_local! {
    static WORK: Cell<Option<fn()>> = const { Cell::new(None) };
}

pub struct Watch {
    window: HWND,
}

impl Watch {
    pub fn new(work: fn()) -> Result<Self, String> {
        const CLASS: PCWSTR = w!("boomrust.clipboard");
        register_class(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        WORK.set(Some(work));
        // SAFETY: the class is registered, and all other arguments are plain values.
        unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance()),
                None,
            )
            .map_err(|error| reason(&error))?;
            // From here on, dropping it destroys the window.
            let watch = Self { window };
            AddClipboardFormatListener(window).map_err(|error| reason(&error))?;
            Ok(watch)
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        WORK.set(None);
        // SAFETY: `new` made the window, on this thread.
        unsafe {
            let _ = RemoveClipboardFormatListener(self.window);
            let _ = DestroyWindow(self.window);
        }
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    if message == WM_CLIPBOARDUPDATE {
        if let Some(work) = WORK.get() {
            work();
        }
        return LRESULT(0);
    }
    // SAFETY: Windows calls this with valid arguments, and they are passed on as they are.
    unsafe { DefWindowProcW(window, message, wide, long) }
}

/// Why this can't work here at all.
pub fn problem() -> Option<&'static str> {
    None
}

/// What the user has to allow first.
pub fn advice() -> Option<&'static str> {
    None
}
