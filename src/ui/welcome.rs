//! The first window a new user sees: the shortcut and the permission.

use gpui::{Context, Div, Entity, Pixels, Size, Window, div, prelude::*, px, size};

use super::{
    controls::{Caps, Colors, HERO, alert, button, heading, keycaps, main_button, switch, words},
    outside::Shared,
    page::Page,
    permission_field::PermissionField,
    settings::{UPDATES, UPDATES_NOTE},
    shortcut_field::ShortcutField,
};
use crate::{
    core::{
        message::{FromWindow, ToWindow},
        settings::{Change, Switch},
        shortcut::{Keeper, Purpose},
        words,
    },
    platform::permission,
};

pub struct Welcome {
    shortcut: Entity<ShortcutField>,
    pub permission: Entity<PermissionField>,
    problem: Option<String>,
    has_tray: bool,
    /// Whether to look for updates. `None` if this boomrust can't.
    updates: Option<bool>,
    outside: Shared,
    page: Page,
    /// What the window was made as large as.
    fitted: Option<Size<Pixels>>,
}

impl Welcome {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // This window shows only while there is no settings file, so create it.
        let file = outside.settings_file();
        let problem = file.create().err();
        let has_tray = outside.has_tray();
        let updates = outside.has_updates().then(|| file.load().settings.updates);
        let field =
            cx.new(|cx| ShortcutField::new(outside.clone(), &[Purpose::Choose], window, cx));
        // The large keys follow it.
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        let permission = cx.new(|cx| PermissionField::new(outside.clone(), window, cx));
        cx.observe(&permission, |_, _, cx| cx.notify()).detach();
        Self {
            shortcut: field,
            permission,
            problem: problem.map(|reason| format!("Settings could not be saved: {reason}")),
            has_tray,
            updates,
            outside,
            page: Page::new(window, cx),
            fitted: None,
        }
    }

    fn set_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        let change = Change::Switch(Switch::Updates, on);
        match self.outside.settings_file().save(&change) {
            Ok(()) => {
                self.updates = Some(on);
                self.outside.send(FromWindow::SettingsChanged);
            }
            Err(reason) => self.problem = Some(format!("Settings could not be saved: {reason}")),
        }
        cx.notify();
    }

    /// Makes the window as high as what it shows, and again when that changes. In between, it stays as
    /// the user made it.
    fn fit(&mut self, window: &mut Window) {
        let now = window.viewport_size();
        let Some(height) = self.page.whole_height(window) else {
            return;
        };
        let wanted = size(now.width, height);
        let before = self.fitted.replace(wanted);
        // Another width breaks the lines elsewhere. That is the user's doing.
        let is_new = before.is_none_or(|before| before.width == wanted.width && before != wanted);
        if is_new && now != wanted && !window.is_maximized() && !window.is_fullscreen() {
            window.resize(wanted);
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        self.shortcut
            .update(cx, |field, cx| field.hear(message, cx));
    }
}

/// How high the window opens. Except on a Mac, it then fits what it shows, so this only has to be near.
pub fn height(outside: &Shared) -> f32 {
    if cfg!(target_os = "macos") {
        return if outside.has_updates() { 700.0 } else { 640.0 };
    }
    let tray = if outside.has_tray() { 0.0 } else { 75.0 };
    let permission = if permission::is_needed() { 135.0 } else { 0.0 };
    let updates = if outside.has_updates() { 90.0 } else { 0.0 };
    385.0 + tray + permission + updates
}

/// One thing to do before the first capture.
fn step(name: &'static str, field: impl IntoElement) -> Div {
    div()
        .pt(px(24.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(heading(name))
        .child(field)
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Until the permission is known, the text is only there for a moment.
        if !cfg!(target_os = "macos") && self.permission.read(cx).is_known() {
            cx.defer_in(window, |this, window, _| this.fit(window));
        }
        let colors = Colors::of(window);
        let keys = self.shortcut.read(cx).keys();
        // A program sees other windows only where it can also have its own shortcuts.
        let sees_windows = self.shortcut.read(cx).keeper() == Keeper::Boomrust;
        let title = match keys {
            Some(_) => "Press these keys to capture",
            None => "Capture a part of the screen",
        };
        let first = match sees_windows {
            true => "Then drag over a part of the screen or click a window.",
            false => "Drag over what you want.",
        };
        let intro = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(heading(title).aria_level(1).text_size(px(HERO)))
            .children(keys.map(|keys| keycaps("welcome-keys", keys, Caps::Large, colors)))
            .child(
                words(
                    "intro",
                    format!(
                        "{first} Copy it, save it or draw on it. Pictures stay on this {}.",
                        words::COMPUTER
                    ),
                )
                .text_color(colors.quiet),
            )
            .children((!self.has_tray).then(|| {
                words(
                    "no-tray",
                    "This desktop has no place for boomrust's icon. Open boomrust again to see its \
                     settings, or right-click it in the list of programs for everything else.",
                )
                .text_color(colors.quiet)
            }));
        // Only one button at a time should stand out.
        let is_ready =
            !self.shortcut.read(cx).needs_help() && !self.permission.read(cx).needs_help();
        let done = if is_ready { main_button } else { button };
        let done = done("done", "Done", colors);
        let mut sections = vec![intro];
        sections.extend(
            self.problem
                .clone()
                .map(|problem| alert(problem, colors).pt(px(12.0))),
        );
        if permission::is_needed() || self.permission.read(cx).needs_help() {
            sections.push(step("Let boomrust see the screen", self.permission.clone()));
        }
        sections.push(step(
            if sees_windows {
                "Check the shortcut"
            } else {
                "The shortcut"
            },
            self.shortcut.clone(),
        ));
        sections.extend(self.updates.map(|on| {
            div().pt(px(24.0)).child(
                switch("updates", UPDATES, Some(UPDATES_NOTE), on, colors)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_updates(!on, cx))),
            )
        }));
        sections.push(
            div()
                .pt(px(20.0))
                .flex()
                .justify_end()
                .child(done.on_click(|_, window, _| window.remove_window())),
        );
        self.page.show("", colors, None, sections, window, cx)
    }
}
