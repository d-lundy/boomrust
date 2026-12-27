//! The first window a new user sees: the tools, the shortcut and the permission.

use std::time::{Duration, Instant};

use gpui::{App, Context, Div, Entity, Pixels, Size, Window, div, prelude::*, px, size};

use super::{
    controls::{Caps, Colors, HERO, alert, button, heading, keycaps, main_button, switch, words},
    frame,
    outside::Shared,
    page::Page,
    permission_field::PermissionField,
    settings::{UPDATES, UPDATES_NOTE},
    shortcut_field::ShortcutField,
    tools,
};
use crate::{
    core::{
        message::{FromWindow, ToWindow},
        settings::{Change, Settings, Switch},
        shortcut::Keeper,
        words,
    },
    platform::permission,
};

pub struct Welcome {
    shortcut: Entity<ShortcutField>,
    pub permission: Entity<PermissionField>,
    problem: Option<String>,
    has_tray: bool,
    /// Why the clipboard history can't work here.
    no_history: Option<&'static str>,
    settings: Settings,
    /// Whether this boomrust can look for updates.
    has_updates: bool,
    outside: Shared,
    page: Page,
    fitted: Option<Fitted>,
    /// When it was drawn for the first time.
    opened: Option<Instant>,
}

/// What the window was made as large as.
struct Fitted {
    size: Size<Pixels>,
    since: Instant,
    /// How often that was undone.
    undone: u8,
}

impl Welcome {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // This window shows only while there is no settings file, so create it.
        let file = outside.settings_file();
        let problem = file.create().err();
        let has_tray = outside.has_tray();
        let no_history = outside.history_problem();
        let settings = file.load().settings;
        let field = cx.new(|cx| ShortcutField::new(outside.clone(), true, window, cx));
        // The large keys follow it.
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        let permission = cx.new(|cx| PermissionField::new(outside.clone(), window, cx));
        cx.observe(&permission, |_, _, cx| cx.notify()).detach();
        Self {
            shortcut: field,
            permission,
            problem: problem.map(|reason| format!("Settings could not be saved: {reason}")),
            has_tray,
            no_history,
            settings,
            has_updates: outside.has_updates(),
            outside,
            page: Page::new(window, cx),
            fitted: None,
            opened: None,
        }
    }

    fn set(&mut self, switch: Switch, on: bool, cx: &mut Context<Self>) {
        let change = Change::Switch(switch, on);
        match self.outside.settings_file().save(&change) {
            Ok(()) => {
                self.settings.apply(&change);
                let settings = self.settings.clone();
                self.shortcut
                    .update(cx, |field, cx| field.follow(&settings, cx));
                self.outside.send(FromWindow::SettingsChanged);
            }
            Err(reason) => self.problem = Some(format!("Settings could not be saved: {reason}")),
        }
        cx.notify();
    }

    /// Makes the window as high as what it shows, and again when that changes. In between, it stays as
    /// the user made it. On a small screen it is lower, and what it shows can be scrolled.
    fn fit(&mut self, window: &mut Window, cx: &App) {
        /// Room for the bar of the desktop.
        const BESIDE: f32 = 32.0;
        /// While a window opens on Wayland, the desktop can still change its width, or send sizes from
        /// before. So for this long it insists on its own height, but never forever, in case the
        /// desktop really wants another.
        const SETTLING: Duration = Duration::from_secs(2);
        const TRIES: u8 = 10;
        let now = window.viewport_size();
        let Some(height) = self.page.whole_height(window) else {
            return;
        };
        let screen = window
            .display(cx)
            .map(|display| display.visible_bounds().size);
        // The shadow may reach over the edge.
        let [above, _, below, _] = frame::shadow(window);
        let room = screen.map_or(height, |screen| screen.height - px(BESIDE) + above + below);
        let wanted = size(now.width, height.min(room));
        let time = cx.background_executor().now();
        let opened = *self.opened.get_or_insert(time);
        let is_wanted = match &mut self.fitted {
            Some(before) if before.size == wanted => {
                let is_undone = now != wanted
                    && time.duration_since(before.since) < SETTLING
                    && before.undone < TRIES;
                before.undone += u8::from(is_undone);
                is_undone
            }
            before => {
                // Another width breaks the lines elsewhere. Later than this, that is the user's doing.
                let is_new = time.duration_since(opened) < SETTLING
                    || before
                        .as_ref()
                        .is_none_or(|before| before.size.width == wanted.width);
                *before = Some(Fitted {
                    size: wanted,
                    since: time,
                    undone: if is_new { 0 } else { TRIES },
                });
                is_new && now != wanted
            }
        };
        if is_wanted && !window.is_maximized() && !window.is_fullscreen() {
            window.resize(wanted);
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        self.shortcut
            .update(cx, |field, cx| field.hear(message, cx));
    }
}

/// How high the window opens. It then fits what it shows, so this only has to be near.
pub fn height(outside: &Shared) -> f32 {
    let tray = if outside.has_tray() { 0.0 } else { 75.0 };
    let permission = if permission::is_needed() { 135.0 } else { 0.0 };
    let updates = if outside.has_updates() { 90.0 } else { 0.0 };
    575.0 + tray + permission + updates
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
        if self.permission.read(cx).is_known() {
            cx.defer_in(window, |this, window, cx| this.fit(window, cx));
        }
        let colors = Colors::of(window);
        let keys = self.shortcut.read(cx).keys();
        // A program sees other windows only where it can also have its own shortcuts.
        let sees_windows = self.shortcut.read(cx).keeper() == Keeper::Boomrust;
        let tools = self.settings.tools();
        let title = match keys {
            Some(_) => "Press these keys to capture",
            None if tools.screenshots => "Capture a part of the screen",
            None if tools.recording => "Record a part of the screen",
            None if tools.color_picker => "Pick a color from the screen",
            None if tools.copy_text => "Copy text from the screen",
            None if tools.clipboard_history => "Find what you copied before",
            None if tools.keep_awake => "Keep the computer awake",
            None => "Turn on what you want to use",
        };
        let computer = words::COMPUTER;
        let menu = match self.has_tray {
            true => words::TRAY_MENU,
            false => "menu that you get with a right-click on boomrust",
        };
        let text = match sees_windows {
            _ if !tools.any() => "While all tools are off, nothing of them runs.".into(),
            _ if !tools.use_screen() && tools.clipboard_history => format!(
                "Copy as usual. Choose Clipboard History in the {menu} to find it again. Everything \
                 stays on this {computer}, and is forgotten when you quit boomrust."
            ),
            _ if !tools.use_screen() => {
                format!("Choose Keep Awake in the {menu}, and for how long.")
            }
            _ if !tools.saves() && !tools.color_picker => {
                format!("Choose Copy Text from Screen in the {menu}, then drag over the text.")
            }
            _ if !tools.saves() => {
                format!("Choose Pick a Color in the {menu}, then click the color to copy it.")
            }
            _ if !tools.screenshots => {
                format!(
                    "Choose Record in the {menu}, then drag over what you want. Videos stay on this \
                     {computer}."
                )
            }
            true => format!(
                "Then drag over a part of the screen or click a window. Copy it, save it or draw on \
                 it. Pictures stay on this {computer}."
            ),
            false => format!(
                "Drag over what you want. Copy it, save it or draw on it. Pictures stay on this \
                 {computer}."
            ),
        };
        let intro = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(heading(title).aria_level(1).text_size(px(HERO)))
            .children(keys.map(|keys| keycaps("welcome-keys", keys, Caps::Large, colors)))
            .child(words("intro", text).text_color(colors.quiet))
            .children((!self.has_tray).then(|| {
                words(
                    "no-tray",
                    "This desktop has no place for boomrust's icon. Open boomrust again to see its \
                     settings, or right-click it in the list of programs for everything else.",
                )
                .text_color(colors.quiet)
            }));
        // Only one button at a time should stand out.
        let needs_permission = tools.use_screen() && self.permission.read(cx).needs_help();
        let is_ready = !self.shortcut.read(cx).needs_help() && !needs_permission;
        let done = if is_ready { main_button } else { button };
        let done = done("done", "Done", colors);
        let mut sections = vec![intro];
        sections.extend(
            self.problem
                .clone()
                .map(|problem| alert(problem, colors).pt(px(12.0))),
        );
        let list = tools::list(
            &self.settings,
            self.no_history,
            false,
            colors,
            |tool, on| cx.listener(move |this, _, _, cx| this.set(tool, on, cx)),
        );
        sections.push(step("Tools", list));
        if needs_permission || tools.use_screen() && permission::is_needed() {
            sections.push(step("Let boomrust see the screen", self.permission.clone()));
        }
        if tools.screenshots {
            sections.push(step(
                if sees_windows {
                    "Check the shortcut"
                } else {
                    "The shortcut"
                },
                self.shortcut.clone(),
            ));
        }
        sections.extend(self.has_updates.then(|| {
            let on = self.settings.updates;
            div().pt(px(24.0)).child(
                switch("updates", UPDATES, Some(UPDATES_NOTE), on, colors).on_click(
                    cx.listener(move |this, _, _, cx| this.set(Switch::Updates, !on, cx)),
                ),
            )
        }));
        // Always in sight, also where the rest has to be scrolled.
        let bottom = div()
            .flex()
            .justify_end()
            .child(done.on_click(|_, window, _| window.remove_window()));
        self.page
            .show("", colors, None, sections, Some(bottom), window, cx)
    }
}
