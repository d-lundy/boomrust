//! Plain system dialogs.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
};

use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSFont, NSMenu, NSMenuItem,
    NSModalResponseOK, NSSavePanel, NSTextField,
};
use objc2_foundation::{NSArray, NSSize, NSString, NSURL, ns_string};
use objc2_uniform_type_identifiers::UTType;

use super::app;
use crate::core::files::{Format, VIDEO};

thread_local! {
    static OPEN: Cell<u32> = const { Cell::new(0) };
}

/// Events keep arriving while a dialog is open, so the app has to ask before it starts
/// anything that would get in its way.
pub fn is_open() -> bool {
    OPEN.get() > 0
}

fn while_open<R>(run: impl FnOnce() -> R) -> R {
    // It would cover the dialog.
    app::end_drawing();
    OPEN.set(OPEN.get() + 1);
    let result = run();
    OPEN.set(OPEN.get() - 1);
    result
}

/// Shows a message with one action and a "Not Now" button. Returns true for the action.
pub fn ask(mtm: MainThreadMarker, title: &str, text: &str, action: &str) -> bool {
    choose(mtm, title, text, action, "Not Now")
}

/// Shows a message with two buttons. Returns true for the first.
pub fn choose(mtm: MainThreadMarker, title: &str, text: &str, first: &str, second: &str) -> bool {
    show(mtm, title, text, &[first, second])
}

pub fn error(mtm: MainThreadMarker, title: &str, reason: &str) {
    show(mtm, title, reason, &["OK"]);
}

fn come_forward(mtm: MainThreadMarker) {
    #[expect(
        deprecated,
        reason = "the replacement does not bring a menu bar app forward"
    )]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

fn show(mtm: MainThreadMarker, title: &str, text: &str, buttons: &[&str]) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    for button in buttons {
        alert.addButtonWithTitle(&NSString::from_str(button));
    }
    come_forward(mtm);
    while_open(|| alert.runModal()) == NSAlertFirstButtonReturn
}

/// The usual editing keys work in a dialog's text field only if a menu has them, and
/// boomrust has no menu of its own.
fn with_edit_menu<R>(mtm: MainThreadMarker, run: impl FnOnce() -> R) -> R {
    let edit = NSMenu::new(mtm);
    for (title, action, key) in [
        ("Undo", sel!(undo:), "z"),
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
    ] {
        // SAFETY: text fields implement these standard methods.
        unsafe {
            edit.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
    }
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&edit));
    let menu = NSMenu::new(mtm);
    menu.addItem(&item);
    let app = NSApplication::sharedApplication(mtm);
    let before = app.mainMenu();
    app.setMainMenu(Some(&menu));
    let result = run();
    app.setMainMenu(before.as_deref());
    result
}

/// Asks for a line of text. `None` means that the user cancelled.
pub fn ask_text(mtm: MainThreadMarker, title: &str, text: &str, now: &str) -> Option<String> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    alert.addButtonWithTitle(ns_string!("Save"));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    let field = NSTextField::textFieldWithString(&NSString::from_str(now), mtm);
    field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
    field.setFrameSize(NSSize::new(360.0, 24.0));
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));
    come_forward(mtm);
    let answer = while_open(|| with_edit_menu(mtm, || alert.runModal()));
    (answer == NSAlertFirstButtonReturn).then(|| field.stringValue().to_string())
}

/// Asks where to save a picture.
pub fn save_path(
    mtm: MainThreadMarker,
    name: &str,
    format: Format,
    folder: Option<&Path>,
) -> Option<PathBuf> {
    let others = Format::ALL.into_iter().filter(|other| *other != format);
    let extensions: Vec<_> = std::iter::once(format)
        .chain(others)
        .map(Format::extension)
        .collect();
    ask_where(mtm, name, &extensions, folder)
}

/// Asks where to save a recording.
pub fn save_video_path(
    mtm: MainThreadMarker,
    name: &str,
    folder: Option<&Path>,
) -> Option<PathBuf> {
    ask_where(mtm, name, &[VIDEO], folder)
}

/// The first extension is the one to start with. macOS itself asks before replacing a file.
fn ask_where(
    mtm: MainThreadMarker,
    name: &str,
    extensions: &[&str],
    folder: Option<&Path>,
) -> Option<PathBuf> {
    let panel = NSSavePanel::savePanel(mtm);
    let types: Vec<_> = extensions
        .iter()
        .filter_map(|extension| UTType::typeWithFilenameExtension(&NSString::from_str(extension)))
        .collect();
    panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
    panel.setNameFieldStringValue(&NSString::from_str(&format!("{name}.{}", extensions[0])));
    // Without one, or if it is gone, macOS picks a folder.
    if let Some(folder) = folder.filter(|folder| folder.is_dir())
        && let Some(folder) = folder.to_str()
    {
        let folder = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(folder), true);
        panel.setDirectoryURL(Some(&folder));
    }
    come_forward(mtm);
    if while_open(|| with_edit_menu(mtm, || panel.runModal())) != NSModalResponseOK {
        return None;
    }
    let path = panel.URL()?.path()?;
    Some(Path::new(&path.to_string()).to_owned())
}
