//! A keyboard shortcut as text, such as `ctrl+shift+x`.

use std::{fmt, str::FromStr};

use super::{settings::Switch, snap::Place, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// The Windows key on Windows, and Super on Linux.
    pub command: bool,
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    key: Key,
}

/// What a shortcut is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Purpose {
    /// The user chooses with a button or a key.
    #[default]
    Choose,
    Copy,
    Save,
    /// Start or stop a recording.
    Record,
    /// Pick a color from the screen.
    Color,
    /// Copy the text or the QR code in an area.
    Text,
    /// Show what was copied before.
    History,
    /// Change the text on the clipboard.
    Change,
    /// Show which programs have a port open.
    Ports,
    /// Save pictures in another format or size.
    Convert,
    /// Measure something on the screen.
    Ruler,
    /// Find a program and start it.
    Search,
    /// Find a saved text and copy it.
    Snippets,
    /// Show what the computer is busy with.
    Monitor,
    /// Draw over everything.
    Draw,
    /// Move the window in front. One for each `Place`, in the same order.
    SnapLeft,
    SnapRight,
    SnapTop,
    SnapBottom,
    SnapTopLeft,
    SnapTopRight,
    SnapBottomLeft,
    SnapBottomRight,
    SnapFull,
    SnapCenter,
    SnapBack,
}

impl Purpose {
    pub const COUNT: usize = 26;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Choose,
        Self::Copy,
        Self::Save,
        Self::Record,
        Self::Color,
        Self::Text,
        Self::History,
        Self::Change,
        Self::Ports,
        Self::Convert,
        Self::Ruler,
        Self::Search,
        Self::Snippets,
        Self::Monitor,
        Self::Draw,
        Self::SnapLeft,
        Self::SnapRight,
        Self::SnapTop,
        Self::SnapBottom,
        Self::SnapTopLeft,
        Self::SnapTopRight,
        Self::SnapBottomLeft,
        Self::SnapBottomRight,
        Self::SnapFull,
        Self::SnapCenter,
        Self::SnapBack,
    ];

    /// Where it moves the window in front, if it does that.
    pub fn place(self) -> Option<Place> {
        let at = (self as usize).checked_sub(Self::SnapLeft as usize)?;
        Place::ALL.get(at).copied()
    }

    /// What the user reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Choose => "Capture",
            Self::Copy => "Capture and copy",
            Self::Save => "Capture and save",
            Self::Record => "Record",
            Self::Color => "Pick a color",
            Self::Text => "Copy text",
            Self::History => "Clipboard history",
            Self::Change => "Change text",
            Self::Ports => "Open ports",
            Self::Convert => "Convert pictures",
            Self::Ruler => "Measure the screen",
            Self::Search => "Quick search",
            Self::Snippets => "Text snippets",
            Self::Monitor => "System monitor",
            Self::Draw => "Draw on screen",
            Self::SnapLeft => "Snap to the left half",
            Self::SnapRight => "Snap to the right half",
            Self::SnapTop => "Snap to the top half",
            Self::SnapBottom => "Snap to the bottom half",
            Self::SnapTopLeft => "Snap to the top left",
            Self::SnapTopRight => "Snap to the top right",
            Self::SnapBottomLeft => "Snap to the bottom left",
            Self::SnapBottomRight => "Snap to the bottom right",
            Self::SnapFull => "Fill the screen",
            Self::SnapCenter => "Center the window",
            Self::SnapBack => "Put the window back",
        }
    }

    /// Why another one can't have the same keys.
    pub fn uses_it(self) -> String {
        format!("boomrust already uses it for “{}”.", self.name())
    }

    /// The tool that it belongs to. While that is off, the shortcut is too.
    pub fn tool(self) -> Switch {
        match self {
            Self::Record => Switch::Recording,
            Self::Color => Switch::ColorPicker,
            Self::Text => Switch::CopyText,
            Self::History => Switch::ClipboardHistory,
            Self::Change => Switch::ChangeText,
            Self::Ports => Switch::PortFinder,
            Self::Convert => Switch::ConvertPictures,
            Self::Ruler => Switch::ScreenRuler,
            Self::Search => Switch::QuickSearch,
            Self::Snippets => Switch::TextSnippets,
            Self::Monitor => Switch::SystemMonitor,
            Self::Draw => Switch::DrawOnScreen,
            Self::Choose | Self::Copy | Self::Save => Switch::Screenshots,
            _ => Switch::SnapWindows,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Choose => "choose",
            Self::Copy => "copy",
            Self::Save => "save",
            Self::Record => "record",
            Self::Color => "color",
            Self::Text => "text",
            Self::History => "history",
            Self::Change => "change",
            Self::Ports => "ports",
            Self::Convert => "convert",
            Self::Ruler => "ruler",
            Self::Search => "search",
            Self::Snippets => "snippets",
            Self::Monitor => "monitor",
            Self::Draw => "draw",
            Self::SnapLeft => "snap-left",
            Self::SnapRight => "snap-right",
            Self::SnapTop => "snap-top",
            Self::SnapBottom => "snap-bottom",
            Self::SnapTopLeft => "snap-top-left",
            Self::SnapTopRight => "snap-top-right",
            Self::SnapBottomLeft => "snap-bottom-left",
            Self::SnapBottomRight => "snap-bottom-right",
            Self::SnapFull => "snap-full",
            Self::SnapCenter => "snap-center",
            Self::SnapBack => "snap-back",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|purpose| purpose.key() == key)
    }
}

/// Who decides which keys capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keeper {
    #[default]
    Boomrust,
    /// The desktop, which asks the user. Only on Linux, as is the next one.
    Desktop,
    /// Only the user, in the settings of the desktop.
    User,
}

/// What happens to a selection without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Then {
    /// Nothing. The buttons appear.
    #[default]
    Choose,
    Copy,
    Save,
    Both,
    /// Record it. The only one that belongs to Recording.
    Record,
    /// Nothing is selected. A click copies the color of one pixel.
    Color,
    /// Copy the text or the QR code in the area.
    Text,
    /// Copy how large the area is, or without one the room around a pixel.
    Measure,
}

impl Then {
    /// What the user can choose for the main shortcut.
    pub const ALL: [Self; 4] = [Self::Choose, Self::Copy, Self::Save, Self::Both];

    pub fn key(self) -> &'static str {
        match self {
            Self::Choose => "choose",
            Self::Copy => "copy",
            Self::Save => "save",
            Self::Both => "copy-and-save",
            Self::Record => "record",
            Self::Color => "color",
            Self::Text => "text",
            Self::Measure => "measure",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let mut all =
            Self::ALL
                .into_iter()
                .chain([Self::Record, Self::Color, Self::Text, Self::Measure]);
        all.find(|then| then.key() == key)
    }

    /// The tool that does it.
    pub fn tool(self) -> Switch {
        match self {
            Self::Record => Switch::Recording,
            Self::Color => Switch::ColorPicker,
            Self::Text => Switch::CopyText,
            Self::Measure => Switch::ScreenRuler,
            Self::Choose | Self::Copy | Self::Save | Self::Both => Switch::Screenshots,
        }
    }

    /// Whether it only takes something from the screen. That is also possible during a recording, and
    /// the pointer would hide what is under it.
    pub fn only_reads(self) -> bool {
        matches!(self, Self::Color | Self::Text | Self::Measure)
    }

    /// Whether it is about the pixel under the pointer, with the screen as it is. Then there are no
    /// windows to click, and no buttons.
    pub fn looks_at_pixels(self) -> bool {
        matches!(self, Self::Color | Self::Measure)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Letter(char),
    Digit(char),
    Function(u8),
    Named(&'static str),
}

const PRINT: &str = "printscreen";

/// Our name, the W3C key code, and what to show.
const NAMED: [(&str, &str, &str); 15] = [
    ("space", "Space", "Space"),
    ("minus", "Minus", "-"),
    ("equal", "Equal", "="),
    ("comma", "Comma", ","),
    ("period", "Period", "."),
    ("slash", "Slash", "/"),
    ("backslash", "Backslash", "\\"),
    ("semicolon", "Semicolon", ";"),
    ("quote", "Quote", "'"),
    ("backquote", "Backquote", "`"),
    ("left", "ArrowLeft", "←"),
    ("right", "ArrowRight", "→"),
    ("up", "ArrowUp", "↑"),
    ("down", "ArrowDown", "↓"),
    (PRINT, "PrintScreen", "PrtSc"),
];

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            command: false,
            control: true,
            option: false,
            shift: true,
            key: Key::Letter('x'),
        }
    }
}

impl Shortcut {
    /// Builds a shortcut from pressed keys. `key` is a character, `f5`, or a name such as
    /// `space`.
    pub fn new(
        command: bool,
        control: bool,
        option: bool,
        shift: bool,
        key: &str,
    ) -> Result<Self, String> {
        let mut letters = key.chars();
        let key = match (letters.next(), letters.next()) {
            (Some(letter), None) if letter.is_ascii_alphabetic() => {
                Key::Letter(letter.to_ascii_lowercase())
            }
            (Some(digit), None) if digit.is_ascii_digit() => Key::Digit(digit),
            _ => {
                let number = key.strip_prefix('f').and_then(|n| n.parse().ok());
                match number {
                    Some(number @ 1..=20) => Key::Function(number),
                    _ => NAMED
                        .iter()
                        .find(|(name, _, shown)| *name == key || shown.eq_ignore_ascii_case(key))
                        .map(|(name, _, _)| Key::Named(name))
                        .ok_or_else(|| format!("The key “{key}” can't be used in a shortcut."))?,
                }
            }
        };
        let works_alone = matches!(key, Key::Function(_) | Key::Named(PRINT));
        if !(command || control || option || works_alone) {
            return Err(if cfg!(windows) {
                "Include Ctrl, Alt or the Windows key, or use a function key.".into()
            } else if cfg!(target_os = "linux") {
                "Include Ctrl, Alt or Super, or use a function key.".into()
            } else {
                "Include Command, Control or Option, or use a function key.".into()
            });
        }
        Ok(Self {
            command,
            control,
            option,
            shift,
            key,
        })
    }

    /// The key's name in the W3C list that `global-hotkey` uses.
    pub fn code(self) -> String {
        match self.key {
            Key::Letter(letter) => format!("Key{}", letter.to_ascii_uppercase()),
            Key::Digit(digit) => format!("Digit{digit}"),
            Key::Function(number) => format!("F{number}"),
            Key::Named(name) => named(name).1.into(),
        }
    }

    /// The key without the held ones, by the name it is stored with.
    pub fn key_name(self) -> String {
        match self.key {
            Key::Letter(key) | Key::Digit(key) => key.into(),
            Key::Function(number) => format!("f{number}"),
            Key::Named(name) => name.into(),
        }
    }

    /// How the system writes it, such as `⌃⇧X` or `Ctrl+Shift+X`.
    pub fn symbols(self) -> String {
        let last = match self.key {
            Key::Letter(letter) => letter.to_ascii_uppercase().into(),
            Key::Digit(digit) => digit.into(),
            Key::Function(number) => format!("F{number}"),
            Key::Named(name) => named(name).2.into(),
        };
        words::keys(self.control, self.option, self.shift, self.command, &last)
    }
}

/// How a desktop's name for some keys should look. GNOME writes `Press <Shift><Control>x`, and KDE
/// `Ctrl+Shift+X`. What is not known stays as it is.
pub fn readable(text: &str) -> String {
    read_gnome(text).unwrap_or_else(|| text.trim().to_owned())
}

fn read_gnome(text: &str) -> Option<String> {
    let mut rest = &text[text.find('<')?..];
    let mut held = [false; 4];
    while let Some((name, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once('>')) {
        let index = match name.to_ascii_lowercase().as_str() {
            "control" | "ctrl" | "primary" => 0,
            "alt" | "mod1" => 1,
            "shift" => 2,
            "super" | "meta" | "mod4" => 3,
            _ => return None,
        };
        held[index] = true;
        rest = after;
    }
    let key = rest.trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    let mut letters = key.chars();
    let last = match (letters.next(), letters.next()) {
        (Some(letter), None) => letter.to_uppercase().collect(),
        _ if key == "Print" => named(PRINT).2.to_owned(),
        _ => key.to_owned(),
    };
    let [control, option, shift, command] = held;
    Some(words::keys(control, option, shift, command, &last))
}

fn named(name: &str) -> (&'static str, &'static str, &'static str) {
    *NAMED
        .iter()
        .find(|(known, _, _)| *known == name)
        .expect("only names from the list are stored")
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.control, "ctrl"),
            (self.option, "alt"),
            (self.shift, "shift"),
            (self.command, "cmd"),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&self.key_name())
    }
}

impl FromStr for Shortcut {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.to_ascii_lowercase();
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key = parts.pop().unwrap_or_default();
        let mut held = [false; 4];
        for part in parts {
            let index = match part {
                "cmd" | "command" => 0,
                "ctrl" | "control" => 1,
                "alt" | "option" => 2,
                "shift" => 3,
                _ => return Err(format!("“{part}” is not a modifier key.")),
            };
            held[index] = true;
        }
        let [command, control, option, shift] = held;
        Self::new(command, control, option, shift, key)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn the_default_is_the_same_on_every_system() {
        let default = Shortcut::default();
        assert_eq!(default.to_string(), "ctrl+shift+x");
        assert_eq!("Control + Shift + X".parse(), Ok(default));
        let shown = if cfg!(target_os = "macos") {
            "⌃⇧X"
        } else {
            "Ctrl+Shift+X"
        };
        assert_eq!(default.symbols(), shown);
        assert_eq!(default.code(), "KeyX");
    }

    #[test]
    fn a_plain_key_is_refused_but_a_function_key_is_not() {
        assert!("a".parse::<Shortcut>().is_err());
        assert!("shift+a".parse::<Shortcut>().is_err());
        assert!("printscreen".parse::<Shortcut>().is_ok());
        assert_eq!("f6".parse::<Shortcut>().unwrap().code(), "F6");
        assert!("cmd+f21".parse::<Shortcut>().is_err());
        assert!("cmd+".parse::<Shortcut>().is_err());
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn keys_of_a_desktop_are_readable() {
        for (text, shown) in [
            ("Press <Shift><Control>x", "Ctrl+Shift+X"),
            ("<Control><Alt>F5", "Ctrl+Alt+F5"),
            ("Press <Shift>Print", "Shift+PrtSc"),
            ("Ctrl+Shift+X", "Ctrl+Shift+X"),
            ("Press <Hyper>x", "Press <Hyper>x"),
            (
                "Press <Control>x or <Control>y",
                "Press <Control>x or <Control>y",
            ),
            ("<", "<"),
        ] {
            assert_eq!(readable(text), shown);
        }
    }

    proptest! {
        #[test]
        fn any_name_of_keys_is_readable(text in ".*") {
            let _ = readable(&text);
        }

        #[test]
        fn text_survives_a_round_trip(
            held in any::<[bool; 4]>(),
            key in "[a-z0-9]|f[1-9]|space|comma|left|printscreen",
        ) {
            if let Ok(shortcut) = Shortcut::new(held[0], held[1], held[2], held[3], &key) {
                prop_assert_eq!(shortcut.to_string().parse(), Ok(shortcut));
            }
        }

        #[test]
        fn any_text_is_accepted_or_refused(text in ".*") {
            let _ = text.parse::<Shortcut>();
        }
    }
}
