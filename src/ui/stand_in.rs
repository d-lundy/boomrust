//! Stands in for the rest of the computer in tests.

use std::{
    cell::RefCell,
    future::ready,
    path::{Path, PathBuf},
    rc::Rc,
};

use tempfile::TempDir;

use super::outside::{Answer, OpenVideo, Outside, ReadText};
use crate::{
    core::{
        files::{Format, LocalTime},
        history::{Look, Source},
        library::Saved,
        message::FromWindow,
        monitor::Counters,
        picture::Picture,
        ports::Open,
        search::Program,
        settings::{SettingsFile, Switch},
        shortcut::{Keeper, Shortcut},
        vault::Key,
    },
    platform::permission::Permission,
};

pub struct StandIn {
    pub folder: TempDir,
    pub sent: RefCell<Vec<FromWindow>>,
    pub copied: RefCell<Vec<Picture>>,
    pub pinned: RefCell<Vec<Picture>>,
    pub copied_text: RefCell<Vec<String>>,
    pub secrets: RefCell<Vec<String>>,
    /// What another program copied.
    pub from_outside: RefCell<Option<String>>,
    pub ports: RefCell<Vec<Open>>,
    pub saved_files: RefCell<fn() -> Vec<Saved>>,
    /// What was shown in the file manager.
    pub shown_files: RefCell<Vec<PathBuf>>,
    pub counters: RefCell<fn() -> Result<Counters, String>>,
    /// Whether programs go on although they were asked to end.
    pub stays: RefCell<bool>,
    pub ended: RefCell<Vec<Open>>,
    /// By their names, and whether it had to be at once.
    pub ended_all: RefCell<Vec<(String, bool)>>,
    pub started: RefCell<Vec<String>>,
    /// The last text was copied with this.
    pub look: RefCell<Option<Look>>,
    pub tool_problem: RefCell<Option<(Switch, &'static str)>>,
    pub save_history_problem: RefCell<Option<&'static str>>,
    /// What the user picks in the save dialog.
    pub save_as: RefCell<Option<PathBuf>>,
    /// The folder that the save dialog started in.
    pub asked_in: RefCell<Option<PathBuf>>,
    pub command: RefCell<Option<String>>,
    pub pressed: RefCell<Option<&'static str>>,
    pub used_by_system: RefCell<Option<Shortcut>>,
    pub fails: RefCell<bool>,
    pub permission: RefCell<fn() -> Permission>,
    pub permission_to_move: RefCell<fn() -> Permission>,
    pub text_problem: RefCell<Option<&'static str>>,
    pub requests: RefCell<u32>,
    pub at_login: RefCell<bool>,
    pub keeper: RefCell<Keeper>,
    pub has_no_tray: RefCell<bool>,
    pub has_no_updates: RefCell<bool>,
}

impl StandIn {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            folder: tempfile::tempdir().unwrap(),
            sent: RefCell::default(),
            copied: RefCell::default(),
            pinned: RefCell::default(),
            copied_text: RefCell::default(),
            secrets: RefCell::default(),
            from_outside: RefCell::default(),
            ports: RefCell::default(),
            saved_files: RefCell::new(Vec::new),
            shown_files: RefCell::default(),
            counters: RefCell::new(|| Err("it is only a test".into())),
            stays: RefCell::default(),
            ended: RefCell::default(),
            ended_all: RefCell::default(),
            started: RefCell::default(),
            look: RefCell::default(),
            tool_problem: RefCell::default(),
            save_history_problem: RefCell::default(),
            save_as: RefCell::default(),
            asked_in: RefCell::default(),
            command: RefCell::default(),
            pressed: RefCell::default(),
            used_by_system: RefCell::default(),
            fails: RefCell::default(),
            permission: RefCell::new(|| Permission::Granted),
            permission_to_move: RefCell::new(|| Permission::Granted),
            text_problem: RefCell::new(None),
            requests: RefCell::default(),
            at_login: RefCell::default(),
            keeper: RefCell::default(),
            has_no_tray: RefCell::default(),
            has_no_updates: RefCell::default(),
        })
    }

    fn result(&self) -> Result<(), String> {
        if *self.fails.borrow() {
            return Err("it is only a test".into());
        }
        Ok(())
    }
}

/// Only even numbers have one.
fn preview(id: u64) -> Option<Picture> {
    let rgba = [id as u8, 0, 0, 255].repeat(4);
    id.is_multiple_of(2)
        .then(|| Picture::new(2, 2, rgba).ok())?
}

impl Outside for StandIn {
    fn settings_file(&self) -> SettingsFile {
        SettingsFile::new(self.folder.path().join("settings.toml"))
    }

    fn send(&self, message: FromWindow) {
        self.sent.borrow_mut().push(message);
    }

    fn copy_picture(&self, picture: &Picture) -> Result<(), String> {
        self.result()?;
        self.copied.borrow_mut().push(picture.clone());
        Ok(())
    }

    fn pin(&self, picture: &Picture) -> Result<(), String> {
        self.result()?;
        self.pinned.borrow_mut().push(picture.clone());
        Ok(())
    }

    fn paste_picture(&self) -> Result<Picture, String> {
        self.copied
            .borrow()
            .last()
            .cloned()
            .ok_or_else(|| "There is no picture on the clipboard.".into())
    }

    fn copy_text(&self, text: &str) -> Result<(), String> {
        self.copied_text.borrow_mut().push(text.into());
        self.result()
    }

    fn copy_secret(&self, text: &str) -> Result<(), String> {
        self.secrets.borrow_mut().push(text.into());
        self.result()
    }

    fn copied_text(&self) -> ReadText {
        let text = self.from_outside.borrow().clone();
        Box::new(|| text)
    }

    fn counters(&self) -> fn() -> Result<Counters, String> {
        *self.counters.borrow()
    }

    fn open_ports(&self) -> Result<Vec<Open>, String> {
        Ok(self.ports.borrow().clone())
    }

    fn programs(&self) -> fn() -> Vec<Program> {
        || {
            let names = ["Calendar", "Notes", "Visual Studio Code"];
            let one = |name: &str| Program {
                name: name.into(),
                place: format!("/{name}"),
            };
            names.map(one).into()
        }
    }

    fn start_program(&self, program: &Program) -> Result<(), String> {
        self.result()?;
        self.started.borrow_mut().push(program.name.clone());
        Ok(())
    }

    fn end_all(&self, name: &str, at_once: bool) -> Result<(), String> {
        self.result()?;
        self.ended_all.borrow_mut().push((name.into(), at_once));
        Ok(())
    }

    fn end_program(&self, open: &Open, at_once: bool) -> Result<(), String> {
        self.result()?;
        self.ended.borrow_mut().push(open.clone());
        if at_once || !*self.stays.borrow() {
            let is_other = |other: &Open| other.process != open.process;
            self.ports.borrow_mut().retain(is_other);
        }
        Ok(())
    }

    fn copy_with_look(&self, text: &str, look: Option<&Look>) -> Result<(), String> {
        *self.look.borrow_mut() = look.cloned();
        self.copy_text(text)
    }

    fn kept_picture(&self, _: Source, _: &Key, id: u64) -> Option<Picture> {
        preview(id)
    }

    fn preview(&self) -> fn(Source, &Key, u64) -> Option<Picture> {
        |_, _, id| preview(id)
    }

    fn video(&self) -> OpenVideo {
        |path, _| {
            if path.to_string_lossy().contains("dark") {
                return Err("There is no decoder.".into());
            }
            Ok(Box::new(|at| {
                let tenth = (at / 100_000_000) as u8;
                Picture::new(2, 2, [tenth, 0, 0, 255].repeat(4))
            }))
        }
    }

    fn saved_files(&self) -> fn() -> Vec<Saved> {
        *self.saved_files.borrow()
    }

    fn show_file(&self, path: &Path) {
        self.shown_files.borrow_mut().push(path.to_owned());
    }

    fn trash(&self) -> fn(&Path) -> Result<(), String> {
        |path| std::fs::remove_file(path).map_err(|error| error.to_string())
    }

    fn tool_problem(&self, tool: Switch) -> Option<&'static str> {
        let problem = *self.tool_problem.borrow();
        problem
            .filter(|(other, _)| *other == tool)
            .map(|(_, reason)| reason)
    }

    fn save_history_problem(&self) -> Option<&'static str> {
        *self.save_history_problem.borrow()
    }

    fn history_advice(&self) -> Option<&'static str> {
        None
    }

    fn now(&self) -> u64 {
        1_000_000
    }

    fn recognize(&self) -> fn(&Picture) -> Result<String, String> {
        |picture| Ok(format!("{} wide", picture.size().0))
    }

    fn text_problem(&self) -> Option<&'static str> {
        *self.text_problem.borrow()
    }

    fn ask_where_to_save(&self, _: &str, _: Format, folder: Option<&Path>) -> Answer<PathBuf> {
        *self.asked_in.borrow_mut() = folder.map(Path::to_owned);
        Box::pin(ready(self.save_as.borrow().clone()))
    }

    fn ask_for_command(&self, _: &str) -> Answer<String> {
        Box::pin(ready(self.command.borrow().clone()))
    }

    fn local_time(&self) -> LocalTime {
        LocalTime {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        }
    }

    fn pressed_key(&self) -> Option<&'static str> {
        *self.pressed.borrow()
    }

    fn is_used_by_system(&self, shortcut: Shortcut) -> bool {
        *self.used_by_system.borrow() == Some(shortcut)
    }

    fn open_keyboard_settings(&self) {
        *self.requests.borrow_mut() += 1;
    }

    fn keeper(&self) -> Keeper {
        *self.keeper.borrow()
    }

    fn own_command(&self, action: &str) -> String {
        format!("boomrust {action}")
    }

    fn shortcut_steps(&self, action: &str) -> (&'static str, String) {
        ("Add it in the settings:", self.own_command(action))
    }

    fn has_one_picture(&self) -> bool {
        *self.keeper.borrow() != Keeper::Boomrust
    }

    fn asks_for_display(&self) -> bool {
        *self.keeper.borrow() != Keeper::Boomrust
    }

    fn has_tray(&self) -> bool {
        !*self.has_no_tray.borrow()
    }

    fn log_file(&self) -> PathBuf {
        self.folder.path().join("boomrust.log")
    }

    fn open_settings_file(&self) -> Result<(), String> {
        *self.requests.borrow_mut() += 1;
        self.result()
    }

    fn permission(&self) -> fn() -> Permission {
        *self.permission.borrow()
    }

    fn request_permission(&self) {
        *self.requests.borrow_mut() += 1;
    }

    fn permission_to_move(&self) -> fn() -> Permission {
        *self.permission_to_move.borrow()
    }

    fn request_permission_to_move(&self) {
        *self.requests.borrow_mut() += 1;
    }

    fn has_updates(&self) -> bool {
        !*self.has_no_updates.borrow()
    }

    fn starts_at_login(&self) -> bool {
        *self.at_login.borrow()
    }

    fn set_start_at_login(&self, on: bool) -> Result<(), String> {
        self.result()?;
        *self.at_login.borrow_mut() = on;
        Ok(())
    }
}

/// One of several choices. The arrow keys reach it, not Tab.
pub fn is_choice(node: &str) -> bool {
    node.contains("\"position_in_set\"")
}

/// Whether Tab should go to this part of the accessibility tree.
pub fn is_tab_stop(node: &str) -> bool {
    // Nor in other programs. The keyboard has the system's own shortcuts for them.
    let is_of_window = ["Minimize", "Maximize", "Restore", "Close window"]
        .iter()
        .any(|name| node.contains(&format!("\"label\": \"{name}\"")));
    if is_of_window {
        return false;
    }
    let is_group = node.contains("\"RadioGroup\"") && node.contains("\"Focus\"");
    // "TextInput" is also in the name of the role for many lines.
    let is_text = ["TextInput\"", "\"SearchInput\""]
        .iter()
        .any(|role| node.contains(role));
    is_group || is_text || (node.contains("\"Click\"") && !is_choice(node))
}

/// Checks that every control and text has words for screen readers and that Tab reaches all controls.
pub fn check_controls(cx: &mut gpui::VisualTestContext, at_least: usize) {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree = tree.expect("accessibility is on");
    let mut controls = 0;
    for node in tree.split("\"accesskit_id\"").skip(1) {
        if is_tab_stop(node) || is_choice(node) {
            controls += usize::from(is_tab_stop(node));
            assert!(
                node.contains("\"label\": \"") && !node.contains("\"label\": \"\""),
                "this control has no name: {node}"
            );
            assert!(node.contains("\"role\": \""), "this has no role: {node}");
        }
        // Windows and Linux read the value of a text, and nothing if there is only a label.
        if node.contains("\"role\": \"Label\"") {
            assert!(
                node.contains("\"value\": \""),
                "this text has no words: {node}"
            );
        }
    }
    assert!(controls >= at_least, "only {controls} controls");

    let mut visited = std::collections::HashSet::new();
    let start = cx.update(|window, cx| window.focused(cx));
    for _ in 0..controls + 5 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        let now = cx.update(|window, cx| window.focused(cx));
        assert!(now.is_some(), "Tab lost the focus");
        visited.insert(format!("{now:?}"));
        if now == start {
            break;
        }
    }
    assert!(
        visited.len() >= controls,
        "Tab reached {} of {controls} controls",
        visited.len()
    );
}

/// Presses several keys, written as on macOS.
pub fn keys(cx: &mut gpui::VisualTestContext, keys: &'static str) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(super::keys::native(key));
    }
}

/// Presses a key and lets it go, which is what makes a button click.
pub fn press(cx: &mut gpui::VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}
