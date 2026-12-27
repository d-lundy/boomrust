//! Keys: by what is printed on them where that is a Latin letter, and else by their place.

use super::{MainThread, capture_screen::Key};
use crate::core::shortcut::Shortcut;

/// The names of `core::shortcut`, the number that X11 has for what is printed on the key, its name
/// there, and the number of its place on a keyboard. Function keys are counted instead.
const KEYS: [(&str, u32, &str, u8); 51] = [
    ("a", 0x61, "a", 30),
    ("b", 0x62, "b", 48),
    ("c", 0x63, "c", 46),
    ("d", 0x64, "d", 32),
    ("e", 0x65, "e", 18),
    ("f", 0x66, "f", 33),
    ("g", 0x67, "g", 34),
    ("h", 0x68, "h", 35),
    ("i", 0x69, "i", 23),
    ("j", 0x6a, "j", 36),
    ("k", 0x6b, "k", 37),
    ("l", 0x6c, "l", 38),
    ("m", 0x6d, "m", 50),
    ("n", 0x6e, "n", 49),
    ("o", 0x6f, "o", 24),
    ("p", 0x70, "p", 25),
    ("q", 0x71, "q", 16),
    ("r", 0x72, "r", 19),
    ("s", 0x73, "s", 31),
    ("t", 0x74, "t", 20),
    ("u", 0x75, "u", 22),
    ("v", 0x76, "v", 47),
    ("w", 0x77, "w", 17),
    ("x", 0x78, "x", 45),
    ("y", 0x79, "y", 21),
    ("z", 0x7a, "z", 44),
    ("1", 0x31, "1", 2),
    ("2", 0x32, "2", 3),
    ("3", 0x33, "3", 4),
    ("4", 0x34, "4", 5),
    ("5", 0x35, "5", 6),
    ("6", 0x36, "6", 7),
    ("7", 0x37, "7", 8),
    ("8", 0x38, "8", 9),
    ("9", 0x39, "9", 10),
    ("0", 0x30, "0", 11),
    ("space", 0x20, "space", 57),
    ("minus", 0x2d, "minus", 12),
    ("equal", 0x3d, "equal", 13),
    ("comma", 0x2c, "comma", 51),
    ("period", 0x2e, "period", 52),
    ("slash", 0x2f, "slash", 53),
    ("backslash", 0x5c, "backslash", 43),
    ("semicolon", 0x3b, "semicolon", 39),
    ("quote", 0x27, "apostrophe", 40),
    ("backquote", 0x60, "grave", 41),
    ("left", 0xff51, "Left", 105),
    ("right", 0xff53, "Right", 106),
    ("up", 0xff52, "Up", 103),
    ("down", 0xff54, "Down", 108),
    ("printscreen", 0xff61, "Print", 99),
];

/// What X11 and the desktops call the last key of a shortcut.
pub struct Named {
    pub symbol: u32,
    pub name: String,
    /// Its place on a keyboard, for layouts without this letter.
    pub place: u8,
}

pub fn named(shortcut: Shortcut) -> Option<Named> {
    let name = shortcut.key_name();
    let function = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
    if let Some(number @ 1..=20) = function {
        return Some(Named {
            symbol: 0xffbd + u32::from(number),
            name: format!("F{number}"),
            place: match number {
                1..=10 => 58 + number,
                11..=12 => 76 + number,
                _ => 170 + number,
            },
        });
    }
    let (_, symbol, name, place) = KEYS.iter().find(|(known, ..)| *known == name)?;
    Some(Named {
        symbol: *symbol,
        name: (*name).into(),
        place: *place,
    })
}

/// The shortcut as the desktops write it: `CTRL+SHIFT+x`.
pub fn trigger(shortcut: Shortcut) -> Option<String> {
    let held = [
        (shortcut.control, "CTRL"),
        (shortcut.option, "ALT"),
        (shortcut.shift, "SHIFT"),
        (shortcut.command, "LOGO"),
    ];
    let held = held.into_iter().filter(|(is_held, _)| *is_held);
    let mut keys: Vec<_> = held.map(|(_, name)| name.to_owned()).collect();
    keys.push(named(shortcut)?.name);
    Some(keys.join("+"))
}

/// What a key means on the capture screen. `place` counts as Linux does.
pub fn on_capture_screen(symbol: u32, place: u32) -> Option<Key> {
    Some(match symbol {
        0xff1b => Key::Escape,
        0xff0d | 0xff8d => Key::Return,
        0xff09 | 0xfe20 => Key::Tab,
        0x20 => Key::Space,
        0xff51 | 0xff96 => Key::Left,
        0xff52 | 0xff97 => Key::Up,
        0xff53 | 0xff98 => Key::Right,
        0xff54 | 0xff99 => Key::Down,
        0xffe7..=0xffea => Key::Option,
        0x41..=0x5a | 0x61..=0x7a => Key::Letter((symbol as u8 as char).to_ascii_lowercase()),
        // Other letters, such as Greek ones: what is there on most keyboards.
        _ if symbol > 0xff && symbol < 0xff00 || symbol >= 0x0100_0000 => {
            let mut letters = KEYS.iter().take(26);
            let (name, ..) = letters.find(|(.., at)| u32::from(*at) == place)?;
            Key::Letter(name.chars().next()?)
        }
        _ => return None,
    })
}

/// GPUI knows the pressed key itself here.
pub fn watch(_: MainThread) {}

pub fn pressed_key(_: MainThread) -> Option<&'static str> {
    None
}

/// The desktops do not say which keys they use, so this shows when the user tries a shortcut.
pub fn is_used_by_system(_: Shortcut) -> bool {
    false
}

pub fn open_settings() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_name_and_a_place() {
        let functions = (1..=20).map(|n| format!("f{n}"));
        let names = KEYS.iter().map(|(name, ..)| (*name).to_owned());
        let mut places = Vec::new();
        for name in names.chain(functions) {
            let shortcut = Shortcut::new(false, true, false, false, &name).unwrap();
            let named = named(shortcut).unwrap();
            assert!(!places.contains(&named.place), "{name}");
            places.push(named.place);
        }
        assert_eq!(trigger(Shortcut::default()).unwrap(), "CTRL+SHIFT+x");
        let print = Shortcut::new(true, false, true, false, "printscreen").unwrap();
        assert_eq!(trigger(print).unwrap(), "ALT+LOGO+Print");
    }

    #[test]
    fn letters_work_on_every_keyboard() {
        assert_eq!(on_capture_screen(0x43, 46), Some(Key::Letter('c')));
        // On a French keyboard, A is where Q is on others.
        assert_eq!(on_capture_screen(0x61, 16), Some(Key::Letter('a')));
        // Cyrillic, on the key that has C.
        assert_eq!(on_capture_screen(0x06d3, 46), Some(Key::Letter('c')));
        assert_eq!(on_capture_screen(0xff1b, 1), Some(Key::Escape));
        assert_eq!(on_capture_screen(0xffe1, 42), None);
        assert_eq!(on_capture_screen(0x31, 2), None);
    }
}
