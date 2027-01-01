//! Words and keys that differ between systems, so that every text names the right ones.

const fn pick(macos: &'static str, windows: &'static str, linux: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        macos
    } else if cfg!(windows) {
        windows
    } else {
        linux
    }
}

pub const SYSTEM: &str = pick("macOS", "Windows", "Linux");
/// Where deleted files go.
pub const TRASH: &str = pick("Trash", "Recycle Bin", "Trash");
pub const COMPUTER: &str = pick("Mac", "PC", "computer");
/// Where boomrust's icon is.
pub const TRAY: &str = pick("menu bar", "taskbar", "panel");
/// What opens with a click on it.
pub const TRAY_MENU: &str = pick(
    "menu bar",
    "menu of the taskbar icon",
    "menu of the icon in the panel",
);
/// The key of most commands, as it is written before another key.
pub const COMMAND: &str = pick("⌘", "Ctrl+", "Ctrl+");
pub const OPTION: &str = pick("⌥", "Alt", "Alt");
pub const SHIFT: &str = pick("⇧", "Shift", "Shift");

/// The held keys, in the order in which this system writes them, and the last key.
pub fn keys(control: bool, option: bool, shift: bool, command: bool, last: &str) -> String {
    let held = if cfg!(target_os = "macos") {
        [(control, "⌃"), (option, "⌥"), (shift, "⇧"), (command, "⌘")]
    } else {
        [
            (command, pick("", "Win+", "Super+")),
            (control, "Ctrl+"),
            (option, "Alt+"),
            (shift, "Shift+"),
        ]
    };
    let held = held.into_iter().filter(|(held, _)| *held);
    held.map(|(_, name)| name).chain([last]).collect()
}

/// Takes apart what `keys` put together, one string for each key.
pub fn split_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = text;
    if !cfg!(target_os = "macos") {
        // The last key can be a plus sign itself.
        while let Some((held, more)) = rest.split_once('+').filter(|(held, _)| !held.is_empty()) {
            keys.push(held.into());
            rest = more;
        }
    } else {
        while let Some(held) = rest.chars().next().filter(|key| "⌃⌥⇧⌘".contains(*key)) {
            keys.push(held.into());
            rest = &rest[held.len_utf8()..];
        }
    }
    if !rest.is_empty() {
        keys.push(rest.into());
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_taken_apart_the_way_they_were_put_together() {
        for last in ["4", "Space", "+", "-"] {
            let text = keys(true, false, true, false, last);
            let parts = split_keys(&text);
            assert_eq!(parts.len(), 3, "{text}");
            assert_eq!(parts[2], last);
        }
        assert_eq!(split_keys("F6"), ["F6"]);
    }
}
