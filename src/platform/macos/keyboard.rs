//! Keys by their place on the keyboard, because a global shortcut works that way too.

use std::ptr::{NonNull, null_mut};

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSEventType, NSWorkspace};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL, ns_string};

use crate::core::shortcut::Shortcut;

type SystemKeys = NSArray<NSDictionary<NSString, NSNumber>>;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// Lists the shortcuts of macOS itself, as they are set now.
    fn CopySymbolicHotKeys(out: NonNull<*mut SystemKeys>) -> i32;
}

/// macOS key codes, with the names that `core::shortcut` uses.
const KEYS: [(u16, &str); 70] = [
    (0, "a"),
    (1, "s"),
    (2, "d"),
    (3, "f"),
    (4, "h"),
    (5, "g"),
    (6, "z"),
    (7, "x"),
    (8, "c"),
    (9, "v"),
    (11, "b"),
    (12, "q"),
    (13, "w"),
    (14, "e"),
    (15, "r"),
    (16, "y"),
    (17, "t"),
    (18, "1"),
    (19, "2"),
    (20, "3"),
    (21, "4"),
    (22, "6"),
    (23, "5"),
    (24, "equal"),
    (25, "9"),
    (26, "7"),
    (27, "minus"),
    (28, "8"),
    (29, "0"),
    (31, "o"),
    (32, "u"),
    (34, "i"),
    (35, "p"),
    (37, "l"),
    (38, "j"),
    (39, "quote"),
    (40, "k"),
    (41, "semicolon"),
    (42, "backslash"),
    (43, "comma"),
    (44, "slash"),
    (45, "n"),
    (46, "m"),
    (47, "period"),
    (49, "space"),
    (50, "backquote"),
    (64, "f17"),
    (79, "f18"),
    (80, "f19"),
    (90, "f20"),
    (96, "f5"),
    (97, "f6"),
    (98, "f7"),
    (99, "f3"),
    (100, "f8"),
    (101, "f9"),
    (103, "f11"),
    (105, "f13"),
    (106, "f16"),
    (107, "f14"),
    (109, "f10"),
    (111, "f12"),
    (113, "f15"),
    (118, "f4"),
    (120, "f2"),
    (122, "f1"),
    (123, "left"),
    (124, "right"),
    (125, "down"),
    (126, "up"),
];

pub fn pressed_key(mtm: MainThreadMarker) -> Option<&'static str> {
    let event = NSApplication::sharedApplication(mtm).currentEvent()?;
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    name(event.keyCode())
}

fn name(code: u16) -> Option<&'static str> {
    KEYS.iter()
        .find(|(known, _)| *known == code)
        .map(|(_, name)| *name)
}

/// Whether macOS uses this shortcut for itself. It then never reaches boomrust, and macOS
/// reports no conflict.
pub fn is_used_by_system(shortcut: Shortcut) -> bool {
    let name = shortcut.key_name();
    let Some((code, _)) = KEYS.iter().find(|(_, known)| *known == name) else {
        return false;
    };
    let held = [
        (shortcut.command, 0x100),
        (shortcut.shift, 0x200),
        (shortcut.option, 0x800),
        (shortcut.control, 0x1000),
    ];
    let every = held.iter().map(|(_, bit)| bit).sum::<i32>();
    let held = held.iter().filter(|(on, _)| *on).map(|(_, bit)| bit).sum();

    let mut keys = null_mut();
    // SAFETY: the pointer is valid, and the caller owns the returned list.
    let keys = unsafe {
        CopySymbolicHotKeys(NonNull::from(&mut keys));
        Retained::from_raw(keys)
    };
    keys.is_some_and(|keys| {
        keys.iter().any(|entry| {
            let number = |name| entry.objectForKey(name).map(|number| number.as_i32());
            number(ns_string!("kHISymbolicHotKeyEnabled")).is_some_and(|on| on != 0)
                && number(ns_string!("kHISymbolicHotKeyCode")) == Some(i32::from(*code))
                // Other bits say that it is a function key.
                && number(ns_string!("kHISymbolicHotKeyModifiers")).map(|bits| bits & every)
                    == Some(held)
        })
    })
}

pub fn open_settings() {
    let page = ns_string!("x-apple.systempreferences:com.apple.Keyboard-Settings.extension");
    if let Some(url) = NSURL::URLWithString(page) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_works_in_a_shortcut() {
        for (code, name) in KEYS {
            let shortcut = Shortcut::new(true, false, false, false, name).unwrap();
            assert!(
                shortcut
                    .code()
                    .parse::<global_hotkey::hotkey::Code>()
                    .is_ok()
            );
            assert_eq!(super::name(code), Some(name));
        }
        assert_eq!(name(53), None);
    }

    #[test]
    fn a_shortcut_of_macos_is_noticed() {
        // Which ones are on depends on the Mac, but some always are.
        let used = KEYS.iter().any(|(_, name)| {
            [(true, false), (true, true), (false, false)]
                .into_iter()
                .filter_map(|(command, shift)| {
                    Shortcut::new(command, !command, false, shift, name).ok()
                })
                .any(is_used_by_system)
        });
        assert!(used);
        let unusual = "cmd+ctrl+alt+shift+f19".parse().unwrap();
        assert!(!is_used_by_system(unusual));
        assert!(!is_used_by_system(Shortcut::default()));
    }
}
