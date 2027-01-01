//! Every command and its keys, in one list. The key bindings and the panel that shows them
//! both come from here.

use gpui::{Action, App, KeyBinding, SharedString};

use super::editor::Tool;
use crate::core::{document::Order, drawing, geometry::Turn, text_edit::Move, words};

/// GPUI's own macro also makes them known by name, for programs whose keys are in a file. That is 6 KB
/// that boomrust never uses.
macro_rules! actions {
    ($($name:ident),* $(,)?) => {$(
        #[derive(Clone, Debug, Default, PartialEq, Action)]
        #[action(namespace = boomrust, no_json, no_register)]
        pub struct $name;
    )*};
}

actions!(
    CloseWindow,
    NextControl,
    PreviousControl,
    Undo,
    Redo,
    CopyPicture,
    CopyText,
    PasteImage,
    AddImage,
    PickColor,
    PinPicture,
    ResetPicture,
    Save,
    SaveAs,
    Delete,
    Duplicate,
    NextItem,
    PreviousItem,
    ZoomIn,
    ZoomOut,
    Fit,
    ActualSize,
    Larger,
    Smaller,
    ShowKeys,
    Cancel,
    Confirm,
    Backspace,
    DeleteForward,
    NewLine,
    SelectAll,
    CopyLetters,
    CutLetters,
    PasteLetters,
    MarkNext,
    MarkPrevious,
    CopyMarked,
    CopyPlain,
    PinMarked,
    RemoveMarked,
    ShowCode,
    EditMarked,
    NewSnippet,
    GoBack,
    FindAnything,
    OpenSettings,
);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct Pick(pub Tool);

/// Draws on the screen with this.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct DrawWith(pub drawing::Tool);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct TurnPicture(pub Turn);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct Reorder(pub Order);

/// Moves the selected item or the crop area, or its bottom right corner.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct Nudge {
    pub x: i8,
    pub y: i8,
    pub resize: bool,
}

/// Opens an area of the main window, by its place in the list.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct GoTo(pub usize);

/// Moves the text cursor.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = boomrust, no_json, no_register)]
pub struct Go(pub Move, pub bool);

/// Where keys work: in every window, in the editor, on its picture, and while typing text.
const ANYWHERE: Option<&str> = None;
const EDITOR: Option<&str> = Some("Editor");
const IDLE: Option<&str> = Some("Idle");
const CANVAS: Option<&str> = Some("Canvas && Resting");
const TYPING: Option<&str> = Some("Typing");
/// The window with what was copied, and its search field.
pub const HISTORY: &str = "History";
pub const SEARCH: &str = "Search";
/// The main window. Its keys work in all its areas.
pub const MAIN: &str = "Main";
/// The captures in it.
pub const GRID: &str = "Grid";
/// The window that changes copied text. It has a search field, too.
pub const CHANGE: &str = "Change";
/// The same with open ports.
pub const PORTS: &str = "Ports";
/// The window that checks a file.
pub const CHECK: &str = "Check";
pub const RENAME: &str = "Rename";
pub const PASSWORD: &str = "Password";
/// Only the password itself. Return on a button presses that.
pub const PASSWORD_BOX: &str = "PasswordBox";
/// The window that converts pictures.
pub const CONVERT: &str = "Convert";
/// The quick search.
pub const QUICK: &str = "Quick";
/// The system monitor.
pub const MONITOR: &str = "Monitor";
/// The window with saved texts, and a field with several lines. That one is also `TYPING`.
pub const SNIPPETS: &str = "Snippets";
pub const TEXT_BOX: &str = "Typing TextBox";
/// Drawing on the screen.
pub const DRAW: &str = "Draw";
/// The window that trims a video, and one of its two handles.
pub const TRIM: &str = "Trim";
pub const HANDLE: &str = "Handle";
/// These also work while the panel with all keys is open.
const EDITOR_OR_KEYS: Option<&str> = Some("Editor || Keys");
const IDLE_OR_KEYS: Option<&str> = Some("Idle || Keys");

pub struct Command {
    pub name: &'static str,
    /// As on macOS. `native` says what they are here. The first one is shown.
    pub keys: &'static [&'static str],
    pub bind: fn(&'static str) -> KeyBinding,
}

macro_rules! command {
    ($name:literal, $keys:expr, $action:expr, $place:expr) => {
        Command {
            name: $name,
            keys: &$keys,
            bind: |key| KeyBinding::new(key, $action, $place),
        }
    };
}

/// Shown in the panel, in sections.
pub const COMMANDS: &[(&str, &[Command])] = &[
    (
        "Tools",
        &[
            command!("Select and move", ["v"], Pick(Tool::Select), IDLE),
            command!("Pen", ["p"], Pick(Tool::PEN), IDLE),
            command!("Highlighter", ["h"], Pick(Tool::HIGHLIGHTER), IDLE),
            command!("Arrow", ["a"], Pick(Tool::ARROW), IDLE),
            command!("Line", ["l"], Pick(Tool::LINE), IDLE),
            command!("Rectangle", ["r"], Pick(Tool::RECTANGLE), IDLE),
            command!("Ellipse", ["e"], Pick(Tool::ELLIPSE), IDLE),
            command!("Text", ["t"], Pick(Tool::TEXT), IDLE),
            command!("Number", ["n"], Pick(Tool::MARKER), IDLE),
            command!("Spotlight", ["s"], Pick(Tool::SPOTLIGHT), IDLE),
            command!("Hide", ["x"], Pick(Tool::HIDE), IDLE),
            command!("Crop and rotate", ["c"], Pick(Tool::Crop), IDLE),
            command!("Frame", ["f"], Pick(Tool::Frame), IDLE),
            command!("Take a color from the picture", ["i"], PickColor, IDLE),
            command!("Larger size", ["]"], Larger, IDLE),
            command!("Smaller size", ["["], Smaller, IDLE),
            command!("Add in the middle, or crop", ["enter"], Confirm, CANVAS),
            command!("Stop or deselect", ["escape"], Cancel, EDITOR_OR_KEYS),
        ],
    ),
    (
        "Selected item",
        &[
            command!("Next item", ["."], NextItem, IDLE),
            command!("Previous item", [","], PreviousItem, IDLE),
            command!("Duplicate", ["cmd-d"], Duplicate, EDITOR),
            command!("Bring forward", ["cmd-]"], Reorder(Order::Forward), EDITOR),
            command!("Send backward", ["cmd-["], Reorder(Order::Backward), EDITOR),
            command!("Delete", ["backspace", "delete"], Delete, IDLE),
        ],
    ),
    (
        "Picture",
        &[
            command!("Copy picture", ["cmd-c"], CopyPicture, EDITOR),
            command!(
                "Copy text in the picture",
                ["cmd-shift-c"],
                CopyText,
                EDITOR
            ),
            command!("Pin on top", ["cmd-p"], PinPicture, EDITOR),
            command!("Save", ["cmd-s"], Save, EDITOR),
            command!("Save as", ["cmd-shift-s"], SaveAs, EDITOR),
            command!("Add an image", ["cmd-o"], AddImage, EDITOR),
            command!("Paste an image", ["cmd-v"], PasteImage, EDITOR),
            command!("Undo", ["cmd-z"], Undo, EDITOR),
            command!("Redo", ["cmd-shift-z"], Redo, EDITOR),
            command!("Rotate right", ["cmd-r"], TurnPicture(Turn::Right), EDITOR),
            command!("Rotate left", ["cmd-l"], TurnPicture(Turn::Left), EDITOR),
            command!(
                "Flip left to right",
                ["cmd-shift-h"],
                TurnPicture(Turn::FlipHorizontal),
                EDITOR
            ),
            command!(
                "Flip top to bottom",
                ["cmd-shift-v"],
                TurnPicture(Turn::FlipVertical),
                EDITOR
            ),
            command!(
                "Reset crop, rotation and flip",
                ["cmd-alt-r"],
                ResetPicture,
                EDITOR
            ),
        ],
    ),
    (
        "Window",
        &[
            command!("Zoom in", ["cmd-=", "cmd-+", "cmd-shift-="], ZoomIn, EDITOR),
            command!("Zoom out", ["cmd--"], ZoomOut, EDITOR),
            command!("Actual size", ["cmd-0"], ActualSize, EDITOR),
            command!("Fit to window", ["cmd-9"], Fit, EDITOR),
            command!("Show all keys", ["?", "shift-/"], ShowKeys, IDLE_OR_KEYS),
            command!("Next control", ["tab"], NextControl, ANYWHERE),
            command!("Previous control", ["shift-tab"], PreviousControl, ANYWHERE),
            command!("Close", ["cmd-w", "cmd-q"], CloseWindow, ANYWHERE),
        ],
    ),
];

/// Keys that follow a pattern. The panel describes them in words. `pattern` fills in the names.
pub const PATTERNS: [(&str, &str); 6] = [
    ("Copy a color instead of using it", "{option} click"),
    ("Draw straight or square", "Hold {shift}"),
    ("Move the selected item", "Arrows, {shift} for 10"),
    (
        "Resize the selected item",
        "{option} Arrows, {shift} for 10",
    ),
    ("Add space around the picture", "Crop past its edge"),
    ("Pan", "Scroll, or Space + drag"),
];

/// The key that does this here: `Ctrl` stands in for `Command` on Windows and Linux.
pub fn native(key: &'static str) -> &'static str {
    if !cfg!(target_os = "macos") && key.contains("cmd-") {
        // GPUI wants keys that stay for good. They are few, and asked for once.
        key.replace("cmd-", "ctrl-").leak()
    } else {
        key
    }
}

pub fn pattern(keys: &str) -> SharedString {
    let keys = keys.replace("{option}", words::OPTION);
    keys.replace("{shift}", words::SHIFT).into()
}

pub fn bind(cx: &mut App) {
    let mut bindings: Vec<KeyBinding> = COMMANDS
        .iter()
        .flat_map(|(_, commands)| *commands)
        .flat_map(|command| command.keys.iter().map(|key| (command.bind)(native(key))))
        .collect();

    macro_rules! nudges {
        ($($key:literal $x:literal $y:literal $resize:literal)*) => {
            $(bindings.push(KeyBinding::new($key, Nudge { x: $x, y: $y, resize: $resize }, CANVAS));)*
        };
    }
    nudges! {
        "left" -1 0 false "right" 1 0 false "up" 0 -1 false "down" 0 1 false
        "shift-left" -10 0 false "shift-right" 10 0 false "shift-up" 0 -10 false "shift-down" 0 10 false
        "alt-left" -1 0 true "alt-right" 1 0 true "alt-up" 0 -1 true "alt-down" 0 1 true
        "alt-shift-left" -10 0 true "alt-shift-right" 10 0 true
        "alt-shift-up" 0 -10 true "alt-shift-down" 0 10 true
    }

    // Escape closes the window from everywhere. The others belong to the field, because Return on a
    // button presses that.
    bindings.push(KeyBinding::new(native("cmd-k"), FindAnything, Some(MAIN)));
    bindings.push(KeyBinding::new(native("cmd-,"), OpenSettings, Some(MAIN)));
    for (at, key) in AREA_KEYS.into_iter().enumerate() {
        bindings.push(KeyBinding::new(native(key), GoTo(at), Some(MAIN)));
    }
    for (key, x, y) in [
        ("left", -1, 0),
        ("right", 1, 0),
        ("up", 0, -1),
        ("down", 0, 1),
    ] {
        let nudge = Nudge {
            x,
            y,
            resize: false,
        };
        bindings.push(KeyBinding::new(key, nudge, Some(GRID)));
    }
    for key in ["enter", "cmd-e"] {
        bindings.push(KeyBinding::new(native(key), EditMarked, Some(GRID)));
    }
    bindings.push(KeyBinding::new(native("cmd-c"), CopyMarked, Some(GRID)));
    for key in ["backspace", "delete", "cmd-backspace"] {
        bindings.push(KeyBinding::new(native(key), RemoveMarked, Some(GRID)));
    }
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(HISTORY)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(CHANGE)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(PORTS)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(CONVERT)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(CHECK)));
    bindings.push(KeyBinding::new(native("cmd-o"), AddImage, Some(CHECK)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(RENAME)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(PASSWORD)));
    for key in ["enter", "cmd-c"] {
        bindings.push(KeyBinding::new(native(key), CopyMarked, Some(PASSWORD_BOX)));
    }
    bindings.push(KeyBinding::new(native("cmd-o"), AddImage, Some(RENAME)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(QUICK)));
    bindings.push(KeyBinding::new("escape", CloseWindow, Some(MONITOR)));
    bindings.push(KeyBinding::new(native("cmd-o"), AddImage, Some(CONVERT)));
    bindings.push(KeyBinding::new("escape", GoBack, Some(SNIPPETS)));
    bindings.push(KeyBinding::new(native("cmd-n"), NewSnippet, Some(SNIPPETS)));
    bindings.push(KeyBinding::new(native("cmd-s"), Save, Some(SNIPPETS)));
    bindings.push(KeyBinding::new(native("cmd-enter"), Cancel, Some(SNIPPETS)));
    for key in ["cmd-z", "cmd-shift-z"] {
        let context = Some("TextBox");
        bindings.push(if key == "cmd-z" {
            KeyBinding::new(native(key), Undo, context)
        } else {
            KeyBinding::new(native(key), Redo, context)
        });
    }
    bindings.push(KeyBinding::new(native("cmd-s"), Save, Some(CONVERT)));
    macro_rules! searching {
        ($($key:literal => $action:expr,)*) => {
            $(bindings.push(KeyBinding::new(native($key), $action, Some(SEARCH)));)*
        };
    }
    searching! {
        "down" => MarkNext,
        "up" => MarkPrevious,
        "enter" => CopyMarked,
        "shift-enter" => CopyPlain,
        "cmd-p" => PinMarked,
        "cmd-backspace" => RemoveMarked,
        "cmd-k" => ShowCode,
        "cmd-e" => EditMarked,
    }

    bindings.push(KeyBinding::new("escape", CloseWindow, Some(DRAW)));
    bindings.push(KeyBinding::new(native("cmd-z"), Undo, Some(DRAW)));
    for key in ["backspace", "delete"] {
        bindings.push(KeyBinding::new(key, Delete, Some(DRAW)));
    }
    bindings.push(KeyBinding::new("]", Larger, Some(DRAW)));
    bindings.push(KeyBinding::new("[", Smaller, Some(DRAW)));
    // The same keys as in the editor.
    for (key, tool) in [
        ("p", drawing::Tool::Pen),
        ("a", drawing::Tool::Arrow),
        ("l", drawing::Tool::Line),
        ("r", drawing::Tool::Box),
        ("n", drawing::Tool::Number),
    ] {
        bindings.push(KeyBinding::new(key, DrawWith(tool), Some(DRAW)));
    }

    bindings.push(KeyBinding::new("escape", CloseWindow, Some(TRIM)));
    bindings.push(KeyBinding::new(native("cmd-s"), Save, Some(TRIM)));
    for (key, x, resize) in [
        ("left", -1, false),
        ("right", 1, false),
        ("down", -1, false),
        ("up", 1, false),
        ("shift-left", -1, true),
        ("shift-right", 1, true),
        ("home", -100, false),
        ("end", 100, false),
    ] {
        let nudge = Nudge { x, y: 0, resize };
        bindings.push(KeyBinding::new(key, nudge, Some(HANDLE)));
    }

    // The same in a text on a picture, which has several lines.
    macro_rules! typing {
        ($($key:literal => $action:expr,)*) => {
            $(bindings.push(KeyBinding::new(native($key), $action, TYPING));)*
        };
    }
    macro_rules! both {
        ($($key:literal => $action:expr,)*) => {
            typing! { $($key => $action,)* }
            searching! { $($key => $action,)* }
        };
    }
    // Later bindings win, so these take ⌘C and ⌘A from the picture while the user types.
    typing! {
        "enter" => NewLine,
        "shift-enter" => NewLine,
        "cmd-enter" => Cancel,
        "up" => Go(Move::Up, false),
        "down" => Go(Move::Down, false),
        "shift-up" => Go(Move::Up, true),
        "shift-down" => Go(Move::Down, true),
        "cmd-up" => Go(Move::Start, false),
        "cmd-down" => Go(Move::End, false),
        "cmd-shift-up" => Go(Move::Start, true),
        "cmd-shift-down" => Go(Move::End, true),
    }
    both! {
        "backspace" => Backspace,
        "shift-backspace" => Backspace,
        "delete" => DeleteForward,
        "cmd-a" => SelectAll,
        "cmd-c" => CopyLetters,
        "cmd-x" => CutLetters,
        "cmd-v" => PasteLetters,
        "left" => Go(Move::Left, false),
        "right" => Go(Move::Right, false),
        "shift-left" => Go(Move::Left, true),
        "shift-right" => Go(Move::Right, true),
        "home" => Go(Move::LineStart, false),
        "end" => Go(Move::LineEnd, false),
        "cmd-left" => Go(Move::LineStart, false),
        "cmd-right" => Go(Move::LineEnd, false),
        "cmd-shift-left" => Go(Move::LineStart, true),
        "cmd-shift-right" => Go(Move::LineEnd, true),
    }
    if !cfg!(target_os = "macos") {
        // What people expect there on top of that.
        bindings.push(KeyBinding::new("ctrl-y", Redo, EDITOR));
        both! {
            "ctrl-left" => Go(Move::WordLeft, false),
            "ctrl-right" => Go(Move::WordRight, false),
            "ctrl-shift-left" => Go(Move::WordLeft, true),
            "ctrl-shift-right" => Go(Move::WordRight, true),
            "ctrl-home" => Go(Move::Start, false),
            "ctrl-end" => Go(Move::End, false),
            "ctrl-shift-home" => Go(Move::Start, true),
            "ctrl-shift-end" => Go(Move::End, true),
            "shift-home" => Go(Move::LineStart, true),
            "shift-end" => Go(Move::LineEnd, true),
        }
    }
    cx.bind_keys(bindings);
}

/// How the system writes a key, such as `⇧⌘C` or `Ctrl+Shift+C` for `cmd-shift-c`.
pub fn symbols(key: &str) -> SharedString {
    // A minus sign at the end is the key itself.
    let (held, letter) = match key.strip_suffix("--") {
        Some(held) => (held, "-"),
        None => key.rsplit_once('-').unwrap_or(("", key)),
    };
    let last = match letter {
        "enter" if !cfg!(target_os = "macos") => "Enter".into(),
        "enter" => "Return".into(),
        "escape" => "Esc".into(),
        "tab" => "Tab".into(),
        "backspace" if !cfg!(target_os = "macos") => "Backspace".into(),
        "backspace" => "⌫".into(),
        letter => letter.to_uppercase(),
    };
    let is_held = |name| held.split('-').any(|part| part == name);
    let command = is_held("cmd");
    let (control, command) = if cfg!(target_os = "macos") {
        (is_held("ctrl"), command)
    } else {
        (command || is_held("ctrl"), false)
    };
    words::keys(control, is_held("alt"), is_held("shift"), command, &last).into()
}

/// The keys of other windows, for tooltips: what was copied, and drawing.
/// Those of the areas in the main window, from the top.
pub const AREA_KEYS: [&str; 7] = [
    "cmd-1", "cmd-2", "cmd-3", "cmd-4", "cmd-5", "cmd-6", "cmd-7",
];

const HINTS: [(&str, &str); 6] = [
    (super::draw::CLEAR, "backspace"),
    ("Edit", "cmd-e"),
    ("Show as QR Code", "cmd-k"),
    ("Pin", "cmd-p"),
    ("Unpin", "cmd-p"),
    ("Remove", "cmd-backspace"),
];

/// A command's name with its key, for a tooltip.
pub fn hint(name: &'static str) -> SharedString {
    let command = COMMANDS
        .iter()
        .flat_map(|(_, commands)| *commands)
        .find(|command| command.name == name)
        .map(|command| command.keys[0]);
    let of_others = || HINTS.iter().find(|(other, _)| *other == name);
    match command.or_else(|| of_others().map(|(_, key)| *key)) {
        Some(key) => format!("{name}  {}", symbols(key)).into(),
        None => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_the_way_the_system_does() {
        let on = |macos, others| {
            if cfg!(target_os = "macos") {
                macos
            } else {
                others
            }
        };
        for (key, shown) in [
            ("cmd-shift-c", on("⇧⌘C", "Ctrl+Shift+C")),
            ("cmd--", on("⌘-", "Ctrl+-")),
            ("cmd-=", on("⌘=", "Ctrl+=")),
            ("v", "V"),
            ("?", "?"),
            ("escape", "Esc"),
        ] {
            assert_eq!(symbols(key), shown);
        }
    }

    #[test]
    fn no_key_is_used_twice() {
        let mut keys: Vec<_> = COMMANDS
            .iter()
            .flat_map(|(_, commands)| *commands)
            .flat_map(|command| command.keys)
            .collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
