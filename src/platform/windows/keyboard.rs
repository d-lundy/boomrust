//! Keys by what is printed on them, because a global shortcut works that way on Windows.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{VK_F24, VK_SNAPSHOT},
            WindowsAndMessaging::{
                CallNextHookEx, MSG, PM_REMOVE, SetWindowsHookExW, WH_GETMESSAGE, WM_KEYDOWN,
                WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
            },
        },
    },
    core::w,
};

use super::{MainThread, system};
use crate::core::shortcut::Shortcut;

/// The numbers Windows has for keys, with the names that `core::shortcut` uses. Letters and
/// digits are their own number.
const KEYS: [(u16, &str); 15] = [
    (0x20, "space"),
    (0x25, "left"),
    (0x26, "up"),
    (0x27, "right"),
    (0x28, "down"),
    (0x2c, "printscreen"),
    (0xba, "semicolon"),
    (0xbb, "equal"),
    (0xbc, "comma"),
    (0xbd, "minus"),
    (0xbe, "period"),
    (0xbf, "slash"),
    (0xc0, "backquote"),
    (0xdc, "backslash"),
    (0xde, "quote"),
];

const F1: u16 = 0x70;

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz0123456789";

pub fn code(shortcut: Shortcut) -> Option<u16> {
    let name = shortcut.key_name();
    if name.len() == 1 && LETTERS.contains(&name) {
        return Some(name.to_ascii_uppercase().as_bytes()[0].into());
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return Some(F1 + number - 1);
    }
    let found = KEYS.iter().find(|(_, known)| *known == name);
    found.map(|(code, _)| *code)
}

fn name(code: u16) -> Option<&'static str> {
    const FUNCTIONS: [&str; 20] = [
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13", "f14",
        "f15", "f16", "f17", "f18", "f19", "f20",
    ];
    if let Some(name) = FUNCTIONS.get(usize::from(code.wrapping_sub(F1))) {
        return Some(name);
    }
    if let Some(letter) = u8::try_from(code).ok().map(|code| code as char)
        && (letter.is_ascii_uppercase() || letter.is_ascii_digit())
    {
        let at = LETTERS.find(letter.to_ascii_lowercase())?;
        return LETTERS.get(at..=at);
    }
    let found = KEYS.iter().find(|(known, _)| *known == code);
    found.map(|(_, name)| *name)
}

thread_local! {
    static LAST: Cell<u16> = const { Cell::new(0) };
}

/// Remembers which key is pressed, before GPUI sees it. Call this once in a window's process.
pub fn watch(_: MainThread) {
    // SAFETY: the function below follows the rules for this kind of hook. It is only for this
    // thread, and ends with it.
    let _ = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(seen), None, GetCurrentThreadId()) };
}

unsafe extern "system" fn seen(code: i32, how: WPARAM, message: LPARAM) -> LRESULT {
    if code >= 0 && how.0 == PM_REMOVE.0 as usize {
        // SAFETY: Windows passes a message that can be changed.
        let message = unsafe { &mut *(message.0 as *mut MSG) };
        let key = message.wParam.0 as u16;
        match message.message {
            WM_KEYDOWN | WM_SYSKEYDOWN => LAST.set(key),
            // Windows only says that this key was let go, and GPUI knows it not at all. So it
            // becomes a press of a key that no keyboard has.
            WM_KEYUP | WM_SYSKEYUP if key == VK_SNAPSHOT.0 => {
                LAST.set(key);
                message.message = WM_KEYDOWN;
                message.wParam = WPARAM(VK_F24.0.into());
                message.lParam = LPARAM(1);
            }
            _ => {}
        }
    }
    // SAFETY: passes on what arrived.
    unsafe { CallNextHookEx(None, code, how, message) }
}

pub fn pressed_key(_: MainThread) -> Option<&'static str> {
    name(LAST.get())
}

/// Whether Windows uses this shortcut for itself. It then may never reach boomrust.
pub fn is_used_by_system(shortcut: Shortcut) -> bool {
    let is_alone = !(shortcut.command || shortcut.control || shortcut.option || shortcut.shift);
    if shortcut.key_name() == "printscreen" && is_alone {
        // On in Windows 11, unless the user turned it off.
        let setting = system::user_number(
            w!(r"Control Panel\Keyboard"),
            w!("PrintScreenKeyForSnippingEnabled"),
        );
        return setting.map_or_else(is_windows_11, |on| on != 0);
    }
    // Windows keeps all of these for itself, also the ones it does not use yet.
    shortcut.command
}

fn is_windows_11() -> bool {
    use windows::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure knows its size. The manifest names Windows 10, so the number is real.
    let known = unsafe { GetVersionExW(&mut version) };
    known.is_ok() && version.dwBuildNumber >= 22000
}

pub fn open_settings() {
    system::open_settings_page("easeofaccess-keyboard");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_works_in_a_shortcut() {
        let codes = KEYS.iter().map(|(code, _)| *code);
        let letters = LETTERS.to_uppercase();
        let letters = letters.bytes().map(u16::from);
        for code in codes.chain(letters).chain(F1..F1 + 20) {
            let name = name(code).unwrap();
            let shortcut = Shortcut::new(false, true, false, false, name).unwrap();
            assert_eq!(super::code(shortcut), Some(code), "{name}");
        }
        for other in [0, 0x1b, 0x10, 0x84, 0x100, 0xffff] {
            assert_eq!(name(other), None);
        }
    }

    #[test]
    fn a_shortcut_of_windows_is_noticed() {
        assert!(is_used_by_system("cmd+shift+s".parse().unwrap()));
        assert!(!is_used_by_system(Shortcut::default()));
    }
}
