//! The page Settings of the main window. Each change is saved at once.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, PathPromptOptions, PromptButton, PromptLevel,
    Role, Window, div, prelude::*, px,
};

use super::{
    controls::{
        Choice, Colors, Look, SMALL, Urgency, alert, button, choices, dimmed, heading, main_button,
        message, pressable, rows, setting, switch, unavailable, words,
    },
    main_window::{Area, switches_of},
    outside::Shared,
    page::Sections,
    permission_field::{Kind, PermissionField},
    scene::scene,
    shortcut_field::ShortcutField,
};
use crate::core::{
    color::ColorFormat,
    files::{self, Format},
    message::{FromWindow, ToWindow},
    moving::{self, Moved},
    request::LEGAL,
    settings::{Amount, BEFORE, Change, Settings, Switch},
    shortcut::{Keeper, Then},
    snippets::SnippetFile,
    update::{Stage, Wish},
    words,
};
use crate::platform::{self, front_window};

/// Where the key of a saved clipboard history is.
const KEY_STORE: &str = if cfg!(target_os = "macos") {
    "Encrypted on the disk, with the key in your Keychain"
} else if cfg!(windows) {
    "Encrypted on the disk, with a key that only your Windows account can use"
} else {
    "Encrypted on the disk, with the key in the desktop's store for passwords"
};
pub const UPDATES: &str = "Check for updates";
pub const UPDATES_NOTE: &str = "Once a day, on GitHub. Nothing about you or your pictures is sent.";
/// Lines that are longer are hard to follow from a label to its switch.
const WIDTH: f32 = 640.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Areas,
    Shortcuts,
    Captures,
    General,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Areas, Self::Shortcuts, Self::Captures, Self::General];

    /// What one reads, and what a screen reader says.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Areas => ("Areas", "Areas of boomrust"),
            Self::Shortcuts => ("Shortcuts", "Shortcuts"),
            Self::Captures => ("Captures", "Settings for captures"),
            Self::General => ("General", "General"),
        }
    }
}

/// What the switch of an area says.
fn describe(area: Area) -> &'static str {
    match area {
        Area::Captures => "Pictures and videos of your screen",
        Area::Colors => "Pick any color on the screen",
        Area::Clipboard => "Remembers what you copy, only on this computer",
        Area::Files => "Convert and rename many files at once",
        Area::Windows if cfg!(target_os = "macos") => {
            "Moves the window in front. macOS asks for a permission"
        }
        Area::Windows => "Moves the window in front",
        Area::System => "Shows how busy the computer is, and open ports",
        Area::Home | Area::Settings => "",
    }
}

/// Something that belongs to the switch above it.
fn below(what: impl IntoElement) -> AnyElement {
    div().pl(px(24.0)).child(what).into_any_element()
}

/// The settings are others now.
pub struct Changed;

pub struct SettingsPage {
    tab: Tab,
    outside: Shared,
    settings: Settings,
    starts_at_login: bool,
    /// What is known about a newer version.
    update: Stage,
    problem: Option<String>,
    /// What happened with a file for another computer.
    moved: Option<String>,
    /// Whether what few people need is shown as well.
    more: bool,
    pub(super) shortcut: Entity<ShortcutField>,
    pub(super) permission: Entity<PermissionField>,
    moving: Entity<PermissionField>,
    pub(super) sections: Sections,
}

impl EventEmitter<Changed> for SettingsPage {}

impl SettingsPage {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let loaded = outside.settings_file().load();
        let shortcut = cx.new(|cx| ShortcutField::new(outside.clone(), window, cx));
        let mut ask = |kind| cx.new(|cx| PermissionField::new(outside.clone(), kind, window, cx));
        let (permission, moving) = (ask(Kind::SeeScreen), ask(Kind::MoveWindows));
        cx.observe(&shortcut, |_, _, cx| cx.notify()).detach();
        cx.observe(&permission, |_, _, cx| cx.notify()).detach();
        cx.observe(&moving, |_, _, cx| cx.notify()).detach();
        // A shortcut that can't work needs the user.
        let tab = match shortcut.read(cx).needs_help() {
            true => Tab::Shortcuts,
            false => Tab::default(),
        };
        Self {
            tab,
            settings: loaded.settings,
            problem: loaded.problem,
            moved: None,
            more: false,
            starts_at_login: outside.starts_at_login(),
            update: Stage::Quiet,
            shortcut,
            permission,
            moving,
            outside,
            sections: Sections::default(),
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::SettingsChanged => {
                let loaded = self.outside.settings_file().load();
                self.settings = loaded.settings;
                self.problem = loaded.problem;
                return self.follow_settings(cx);
            }
            ToWindow::Update(stage) => {
                self.update = stage;
                return cx.notify();
            }
            ToWindow::ShortcutFailed(..) => self.open(Tab::Shortcuts, cx),
            _ => {}
        }
        self.shortcut
            .update(cx, |field, cx| field.hear(message, cx));
    }

    /// Whether these are the ones that the page shows.
    pub fn shows(&self, settings: &Settings) -> bool {
        self.settings == *settings
    }

    pub fn knows(&self, update: &Stage) -> bool {
        self.update == *update
    }

    /// Whether something can't work until the user has done something here.
    pub fn needs_help(&self, cx: &gpui::App) -> bool {
        self.shortcut.read(cx).needs_help()
    }

    /// The user goes elsewhere.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.shortcut.update(cx, |field, cx| field.leave(cx));
    }

    /// The shortcuts of what is off are not shown.
    fn follow_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        self.shortcut
            .update(cx, |field, cx| field.follow(&settings, cx));
        cx.notify();
    }

    pub fn open(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.leave(cx);
            self.tab = tab;
            self.more = false;
            self.sections.to_top();
        }
        cx.notify();
    }

    /// The page with the shortcuts, from those of this area on.
    pub fn show_keys_of(&mut self, area: Area, cx: &mut Context<Self>) {
        self.open(Tab::Shortcuts, cx);
        if let Some(place) = self.shortcut.read(cx).place_of(area) {
            self.sections
                .show_from(place + usize::from(self.problem.is_some()));
        }
    }

    fn change(&mut self, change: &Change, cx: &mut Context<Self>) {
        self.change_all(std::slice::from_ref(change), cx);
    }

    fn change_all(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        match self.outside.settings_file().save_all(changes) {
            Ok(()) => {
                for change in changes {
                    self.settings.apply(change);
                }
                // The menu shows some of them too, and what an area does starts at once.
                let is_elsewhere = |change: &Change| {
                    matches!(
                        change,
                        Change::Switch(..) | Change::Amount(..) | Change::ColorFormat(_)
                    )
                };
                if changes.iter().any(is_elsewhere) {
                    self.outside.send(FromWindow::SettingsChanged);
                }
                // A bad value in the file stays bad until the user changes that one.
                self.problem = self.outside.settings_file().load().problem;
                self.follow_settings(cx);
                cx.emit(Changed);
            }
            Err(reason) => {
                self.problem = Some(format!("This setting could not be saved: {reason}"));
            }
        }
        cx.notify();
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let chosen: Option<PathBuf> = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            if let Some(folder) = chosen {
                let _ = this.update(cx, |this, cx| {
                    this.change(&Change::Folder(Some(folder)), cx);
                });
            }
        })
        .detach();
    }

    fn set_login(&mut self, on: bool, cx: &mut Context<Self>) {
        self.problem = self
            .outside
            .set_start_at_login(on)
            .err()
            .map(|reason| format!("Starting at login could not be changed: {reason}"));
        self.starts_at_login = self.outside.starts_at_login();
        cx.notify();
    }

    fn step_quality(&mut self, by: i16, cx: &mut Context<Self>) {
        let quality = (i16::from(self.settings.jpeg_quality) + by).clamp(10, 100);
        self.change(&Change::JpegQuality(quality as u8), cx);
    }

    fn choose_command(&mut self, cx: &mut Context<Self>) {
        let outside = self.outside.clone();
        let now = self.settings.command.clone().unwrap_or_default();
        // The dialog can run its own event loop, so nothing may be borrowed here.
        cx.spawn(async move |this, cx| {
            if let Some(command) = outside.ask_for_command(&now).await {
                let command = (!command.trim().is_empty()).then_some(command);
                let _ = this.update(cx, |this, cx| this.change(&Change::Command(command), cx));
            }
        })
        .detach();
    }

    fn switch(
        &self,
        which: Switch,
        label: &'static str,
        note: Option<&'static str>,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.settings.is_on(which);
        switch(label, label, note, on, colors)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change(&Change::Switch(which, !on), cx);
            }))
            .into_any_element()
    }

    fn heading(name: &'static str) -> Div {
        div().pt(px(24.0)).pb(px(8.0)).child(heading(name))
    }

    /// Shows what few people need, or hides it again.
    fn more_button(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let name = if self.more { "Less" } else { "More" };
        let button = pressable("more", name, Look::Bare, colors)
            .role(Role::Button)
            .aria_expanded(self.more)
            .px(px(2.0))
            .text_color(colors.quiet)
            .child(name)
            .on_click(cx.listener(|this, _, _, cx| {
                this.more = !this.more;
                cx.notify();
            }));
        div().flex().child(button)
    }

    /// What an area can do on this computer.
    fn usable(&self, area: Area) -> impl Iterator<Item = Switch> {
        let all = switches_of(area).iter().copied();
        all.filter(|tool| self.outside.tool_problem(*tool).is_none())
    }

    fn turn(&mut self, area: Area, on: bool, cx: &mut Context<Self>) {
        let all = self.usable(area).map(|tool| Change::Switch(tool, on));
        let all: Vec<_> = all.collect();
        self.change_all(&all, cx);
    }

    /// One switch for each area, and below it only what needs its own.
    fn areas(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let mut all = Vec::new();
        let areas = Area::ALL.into_iter();
        for area in areas.filter(|area| !switches_of(*area).is_empty()) {
            let name = area.name();
            let usable: Vec<_> = self.usable(area).collect();
            if usable.is_empty() {
                let problem = switches_of(area)
                    .iter()
                    .find_map(|tool| self.outside.tool_problem(*tool));
                let reason = problem.unwrap_or_default();
                all.push(unavailable(name, reason, colors).into_any_element());
                continue;
            }
            let on = usable.iter().any(|tool| self.settings.is_on(*tool));
            let area_switch = switch(name, name, Some(describe(area)), on, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.turn(area, !on, cx)));
            all.push(area_switch.into_any_element());
            if on {
                all.extend(self.rest_of(area, &usable, colors, cx));
                all.extend(self.below(area, colors, cx));
            }
        }
        let mut sections: Vec<_> = rows(all, colors).collect();
        let note = words(
            "areas-note",
            "What you turn off disappears from the app, and nothing of it runs. Its settings stay.",
        );
        let note = note.text_color(colors.quiet);
        sections.push(div().pt(px(12.0)).child(note));
        sections
    }

    /// Before there were areas, each part had a switch of its own. Who has used those can have an area of
    /// which only a part is on.
    fn rest_of(
        &self,
        area: Area,
        usable: &[Switch],
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // This one has its own switch below.
        let is_missing =
            |tool: &Switch| !self.settings.is_on(*tool) && *tool != Switch::ClipboardHistory;
        let rest: Vec<_> = usable.iter().copied().filter(is_missing).collect();
        if rest.is_empty() {
            return None;
        }
        let names: Vec<_> = rest.iter().map(|tool| tool.tool_name()).collect();
        let text = format!("Still off: {}", names.join(", "));
        let button = button(("rest", area as usize), "Turn On", colors)
            .aria_label(format!("Turn on the rest of {}", area.name()))
            .on_click(cx.listener(move |this, _, _, cx| {
                let all: Vec<_> = rest.iter().map(|one| Change::Switch(*one, true)).collect();
                this.change_all(&all, cx);
            }));
        let text = words(("rest-text", area as usize), text)
            .text_color(colors.quiet)
            .flex_1()
            .min_w_0();
        let line = div().flex().items_center().gap(px(16.0));
        Some(below(line.child(text).child(button)))
    }

    fn below(&self, area: Area, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        match area {
            Area::Captures => {
                let asks = self.permission.read(cx).needs_help();
                all.extend(asks.then(|| below(self.permission.clone())));
            }
            Area::Colors => {
                // Said once, by the first area that looks at the screen.
                let is_said = switches_of(Area::Captures)
                    .iter()
                    .any(|tool| self.settings.is_on(*tool));
                let asks = !is_said && self.permission.read(cx).needs_help();
                all.extend(asks.then(|| below(self.permission.clone())));
                let format = self.settings.color_format;
                let formats = ColorFormat::ALL.map(|one| {
                    Choice::new(
                        one.name(),
                        one.name(),
                        format == one,
                        cx.listener(move |this, _, _, cx| {
                            this.change(&Change::ColorFormat(one), cx);
                        }),
                    )
                });
                let formats = choices("Copy colors as", formats.into(), colors);
                all.push(below(setting("Copy colors as", None, formats, colors)));
            }
            Area::Clipboard => all.extend(self.clipboard(colors, cx)),
            Area::Windows => {
                if front_window::needs_permission() && self.moving.read(cx).needs_help() {
                    all.push(below(self.moving.clone()));
                }
                if self.settings.snap_shortcuts.iter().all(Option::is_none) {
                    let keys = button("snap-keys", "Choose Keys", colors).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.show_keys_of(Area::Windows, cx);
                        },
                    ));
                    let note = Some("There are none at first, so that none gets in your way");
                    all.push(below(setting(
                        "Keys that move a window",
                        note,
                        keys,
                        colors,
                    )));
                }
            }
            Area::System => all.push(below(self.switch(
                Switch::DisplaySleeps,
                "Let the display turn off",
                Some("While Keep Awake is on, only the computer stays awake"),
                colors,
                cx,
            ))),
            Area::Home | Area::Files | Area::Settings => {}
        }
        all
    }

    /// Whether boomrust remembers what is copied, and how much and for how long.
    fn clipboard(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        const LISTEN: &str = "Remember what I copy";
        if let Some(reason) = self.outside.tool_problem(Switch::ClipboardHistory) {
            return vec![below(unavailable(LISTEN, reason, colors))];
        }
        let note = "What a password manager marks as secret is left out";
        let listens = self.switch(Switch::ClipboardHistory, LISTEN, Some(note), colors, cx);
        let mut all = vec![below(listens)];
        if !self.settings.clipboard_history {
            return all;
        }
        let advice = self.outside.history_advice();
        all.extend(advice.map(|advice| {
            below(message("history-advice", advice, Urgency::WhenQuiet).text_color(colors.error))
        }));
        if self.more {
            const SAVE: &str = "Keep after quitting";
            let problem = self.outside.save_history_problem();
            all.push(below(match problem {
                // There is nothing to switch.
                Some(reason) => unavailable(SAVE, reason, colors).into_any_element(),
                None => self.switch(Switch::SaveHistory, SAVE, Some(KEY_STORE), colors, cx),
            }));
            all.extend(self.amounts(colors, cx).map(below));
            all.push(below(self.switch(
                Switch::CleanLinks,
                "Clean links",
                Some("Copies links from here without tracking, such as utm_source"),
                colors,
                cx,
            )));
        }
        all.push(below(self.more_button(colors, cx)));
        all
    }

    fn amounts(&self, colors: Colors, cx: &mut Context<Self>) -> [Div; 3] {
        let row = |name: &'static str,
                   note: Option<&'static str>,
                   amount: Amount,
                   all: [(u32, &'static str); 3]| {
            let now = self.settings.amount(amount);
            let all = all.map(|(new, label)| {
                Choice::new(
                    label,
                    label,
                    now == new,
                    cx.listener(move |this, _, _, cx| {
                        this.change(&Change::Amount(amount, new), cx)
                    }),
                )
            });
            setting(name, note, choices(name, all.into(), colors), colors)
        };
        [
            row(
                "Keep up to",
                Some("Pinned entries count, but always stay"),
                Amount::Entries,
                [(50, "50 entries"), (200, "200"), (500, "500")],
            ),
            row(
                "Forget after",
                None,
                Amount::Days,
                [(1, "1 day"), (7, "7 days"), (30, "30 days")],
            ),
            row(
                "Space for pictures",
                None,
                Amount::Disk,
                [(100, "100 MB"), (200, "200 MB"), (500, "500 MB")],
            ),
        ]
    }

    /// What a capture does before and after the selection.
    fn capture(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let thens = [
            (Then::Choose, "Ask", "Show the buttons"),
            (Then::Copy, "Copy", "Copy at once"),
            (Then::Save, "Save", "Save at once"),
            (Then::Both, "Both", "Copy and save at once"),
        ]
        .map(|(then, label, name)| {
            Choice::new(
                label,
                name,
                self.settings.then == then,
                cx.listener(move |this, _, _, cx| this.change(&Change::Then(then), cx)),
            )
        });
        let now = self.settings.delay;
        let delay = |seconds: u32, label: String, name: String| {
            Choice::new(
                label,
                name,
                now == seconds,
                cx.listener(move |this, _, _, cx| this.change(&Change::Delay(seconds), cx)),
            )
        };
        let usual = [3, 5, 10];
        let delays = std::iter::once(delay(0, "Off".into(), "No delay".into()))
            .chain(usual.map(|n| delay(n, format!("{n} s"), format!("Wait {n} seconds"))))
            // One from the settings file.
            .chain(
                (now != 0 && !usual.contains(&now))
                    .then(|| delay(now, format!("{now} s"), format!("Wait {now} seconds"))),
            )
            .collect::<Vec<_>>();
        vec![
            setting(
                "After selecting",
                None,
                choices("After selecting", thens.into(), colors),
                colors,
            )
            .into_any_element(),
            setting(
                "Delay after the shortcut",
                Some("Time to open a menu before the screen freezes"),
                choices("Delay after the shortcut", delays, colors),
                colors,
            )
            .into_any_element(),
        ]
    }

    fn saving(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let folder = self.settings.folder.as_ref();
        let places = vec![
            Choice::new(
                "Ask",
                "Ask where to save",
                folder.is_none(),
                cx.listener(|this, _, _, cx| this.change(&Change::Folder(None), cx)),
            ),
            Choice::new(
                "Folder…",
                "Always use a folder…",
                folder.is_some(),
                cx.listener(|this, _, _, cx| this.choose_folder(cx)),
            ),
        ];
        let place = choices("Where to save", places, colors);
        let formats = Format::ALL.map(|format| {
            Choice::new(
                format.name(),
                format.name(),
                self.settings.format == format,
                cx.listener(move |this, _, _, cx| this.change(&Change::Format(format), cx)),
            )
        });
        let mut rows = vec![
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(setting("Where to save", None, place, colors))
                .children(folder.map(|folder| {
                    words("folder-path", folder.display().to_string()).text_color(colors.quiet)
                }))
                .into_any_element(),
        ];
        // Videos have only one.
        if !self.settings.screenshots {
            return rows;
        }
        rows.push(
            setting(
                "Format",
                None,
                choices("Format", formats.into(), colors),
                colors,
            )
            .into_any_element(),
        );
        if self.settings.format == Format::Jpeg {
            let quality = self.settings.jpeg_quality;
            let steps = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .child(
                    dimmed(quality <= 10, colors, |colors| button("lower", "−", colors))
                        .aria_label("Lower quality")
                        .on_click(cx.listener(|this, _, _, cx| this.step_quality(-5, cx))),
                )
                .child(
                    words("quality", quality.to_string())
                        .aria_value(format!("JPEG quality {quality}"))
                        .min_w(px(32.0))
                        .text_center(),
                )
                .child(
                    dimmed(quality >= 100, colors, |colors| {
                        button("higher", "+", colors)
                    })
                    .aria_label("Higher quality")
                    .on_click(cx.listener(|this, _, _, cx| this.step_quality(5, cx))),
                );
            rows.push(setting("JPEG quality", None, steps, colors).into_any_element());
        }
        rows
    }

    /// Everything about pictures and videos of the screen.
    fn captures(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let has_pictures = self.settings.screenshots;
        if !self.settings.tools().saves() {
            let text = "Captures are off, so there is nothing to set.";
            let on = main_button("captures-on", "Turn On Captures", colors)
                .on_click(cx.listener(|this, _, _, cx| this.turn(Area::Captures, true, cx)));
            return vec![
                div().pb(px(12.0)).child(words("captures-off", text)),
                div().flex().child(on),
            ];
        }
        // On Wayland, no program knows where the others have their windows.
        let sees_windows = self.shortcut.read(cx).keeper() == Keeper::Boomrust;
        let mut sections = Vec::new();
        if has_pictures {
            let mut shown = self.settings.clone();
            shown.highlight_windows &= sees_windows;
            sections.push(div().pb(px(16.0)).child(scene(&shown, colors)));
            let mut all = self.capture(colors, cx);
            let mut row = |which, label, note| self.switch(which, label, note, colors, cx);
            all.extend([
                row(Switch::Pointer, "Include the mouse pointer", None),
                row(
                    Switch::Scrolling,
                    "Scrolling capture",
                    Some("A button that captures a whole page while you scroll down in it"),
                ),
            ]);
            sections.extend(rows(all, colors));
        }
        let mut all = self.saving(colors, cx);
        all.push(self.switch(Switch::Sounds, "Play a sound", None, colors, cx));
        sections.push(Self::heading("Saving"));
        sections.extend(rows(all, colors));
        sections.push(Self::heading("In the area Captures"));
        let mut all = vec![self.switch(
            Switch::ListCaptures,
            "List saved captures",
            Some("Turning this off clears the list, and the files stay"),
            colors,
            cx,
        )];
        if has_pictures {
            all.push(self.switch(
                Switch::RecentCaptures,
                "Keep recent captures",
                Some("Also those that you did not save. The last 20, encrypted, until boomrust quits"),
                colors,
                cx,
            ));
        }
        sections.extend(rows(all, colors));
        if self.more {
            sections.push(Self::heading("On the capture screen"));
            sections.extend(rows(self.on_screen(sees_windows, colors, cx), colors));
            if self.settings.recording {
                let mut row = |which, label| self.switch(which, label, None, colors, cx);
                let all = vec![
                    row(Switch::RecordSound, "Record the computer's sound"),
                    row(Switch::RecordMicrophone, "Record the microphone"),
                    row(Switch::RecordPointer, "Show the mouse pointer"),
                ];
                // The bar for it has them too, but not every Linux desktop can show that.
                sections.push(Self::heading("In a recording"));
                sections.extend(rows(all, colors));
            }
            if has_pictures {
                sections.push(Self::heading("After a copy or save"));
                sections.extend(rows(vec![self.command(colors, cx)], colors));
            }
        }
        sections.push(div().pt(px(12.0)).child(self.more_button(colors, cx)));
        sections.extend(self.about_wayland(sees_windows, colors, cx));
        sections
    }

    /// What is there while something is selected or measured.
    fn on_screen(
        &self,
        sees_windows: bool,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let settings = &self.settings;
        let mut row = |which, label, note| self.switch(which, label, note, colors, cx);
        let mut all = Vec::new();
        all.extend(sees_windows.then(|| {
            row(
                Switch::HighlightWindows,
                "Highlight windows",
                Some("W turns this on and off during a capture"),
            )
        }));
        all.push(row(
            Switch::Magnifier,
            "Show the magnifier",
            Some("M turns this on and off during a capture"),
        ));
        all.extend(
            settings
                .screenshots
                .then(|| row(Switch::IconButtons, "Show the buttons as icons", None)),
        );
        all.extend(settings.screen_ruler.then(|| {
            row(
                Switch::RulerPoints,
                "Measure as apps and web pages do",
                Some("On a sharp display, they count several pixels as one"),
            )
        }));
        all
    }

    /// What is different there.
    fn about_wayland(
        &self,
        sees_windows: bool,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut all = Vec::new();
        if !sees_windows {
            let click = "On Wayland, no app can see where other windows are. So a click captures the \
                         whole display.";
            let scales = "GNOME gives apps one picture of all displays. If they have different \
                          scales, captures of the coarser one are a little soft.";
            let is_soft = self.outside.has_one_picture() && cx.displays().len() > 1;
            all.push(match is_soft {
                true => words("wayland-note", format!("{click} {scales}")),
                false => words("wayland-note", click),
            });
        }
        if self.settings.recording && self.outside.asks_for_display() {
            all.push(words(
                "recording-display",
                "The first time you record, your desktop asks which display boomrust may record. \
                 Choose the one with your selection. boomrust cuts the selection out.",
            ));
        }
        let all = all.into_iter();
        all.map(|note| div().pt(px(12.0)).child(note.text_color(colors.quiet)))
            .collect()
    }

    fn general(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let login = self.starts_at_login;
        let mut all = vec![
            switch("login", "Start at login", None, login, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.set_login(!login, cx)))
                .into_any_element(),
        ];
        if cfg!(target_os = "macos") {
            all.push(self.switch(Switch::DockIcon, "Show in the Dock", None, colors, cx));
        }
        all.push(self.switch(
            Switch::Confirmations,
            "Say when it is done",
            Some("A short line on the screen after a copy or save, and when something starts or stops"),
            colors,
            cx,
        ));
        all.push(self.switch(
            Switch::QuickSearch,
            "Search without this window",
            Some("The search can have its own keys, and starts your programs, too"),
            colors,
            cx,
        ));
        if self.outside.has_updates() {
            all.push(self.switch(Switch::Updates, UPDATES, Some(UPDATES_NOTE), colors, cx));
        }
        all.push(self.version(colors, cx));
        all.push(self.moving(colors, cx));
        let mut sections: Vec<_> = rows(all, colors).collect();
        if self.more {
            sections.push(Self::heading("If something is wrong"));
            sections.extend(rows(self.files(colors, cx), colors));
        }
        sections.push(div().pt(px(12.0)).child(self.more_button(colors, cx)));
        let legal = words("legal", LEGAL).text_color(colors.quiet);
        sections.push(div().pt(px(12.0)).child(legal));
        sections
    }

    /// Which version this is, and what is known about a newer one.
    fn version(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        let wish = |id, label: &'static str, wish| {
            button(id, label, colors).on_click(
                cx.listener(move |this, _, _, _| this.outside.send(FromWindow::Update(wish))),
            )
        };
        let mut buttons = Vec::new();
        let text = match &self.update {
            Stage::Quiet => None,
            Stage::Looking => Some("Looking for a newer version…".into()),
            Stage::Newest => Some("This is the newest version.".into()),
            Stage::Found(version, by_itself) => {
                buttons.push(wish("update-news", "What's New", Wish::News));
                buttons.push(
                    main_button(
                        "update",
                        if *by_itself { "Update" } else { "Download…" },
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, _| {
                        this.outside.send(FromWindow::Update(Wish::Update));
                    })),
                );
                Some(format!("boomrust {version} is available."))
            }
            Stage::Getting(version, percent) => {
                buttons.push(wish("update-cancel", "Cancel", Wish::Cancel));
                Some(format!("Getting boomrust {version}: {percent}%"))
            }
            Stage::Ready(version) => Some(format!(
                "boomrust {version} is ready. It starts when nothing else is open: no \
                 editor, recording or pinned picture."
            )),
            Stage::Failed(reason) => Some(reason.clone()),
        };
        let can_look = matches!(self.update, Stage::Quiet | Stage::Newest | Stage::Failed(_));
        if can_look && self.outside.has_updates() {
            buttons.push(wish("update-look", "Check Now", Wish::Look));
        }
        let has_failed = matches!(self.update, Stage::Failed(_));
        let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
        let buttons = div().flex().flex_none().gap(px(4.0)).children(buttons);
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(words("version", version))
                    .child(buttons),
            )
            .children(text.map(|text| {
                let (urgency, color) = match has_failed {
                    true => (Urgency::AtOnce, colors.error),
                    false => (Urgency::WhenQuiet, colors.quiet),
                };
                message("update-text", text, urgency).text_color(color)
            }))
            .into_any_element()
    }

    /// The settings file and the log.
    fn files(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let open = button("open-file", "Open", colors)
            .aria_label("Open the settings file")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Err(reason) = this.outside.open_settings_file() {
                    this.problem = Some(format!("The settings file could not be opened: {reason}"));
                }
                cx.notify();
            }));
        let log = self.switch(
            Switch::Log,
            "Keep a log of times and sizes",
            Some("To find out why something is slow. It holds nothing you captured."),
            colors,
            cx,
        );
        let path = self.settings.log.then(|| {
            words("log-path", self.outside.log_file().display().to_string())
                .text_color(colors.quiet)
        });
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(log)
                .children(path)
                .into_any_element(),
            setting("Settings file", None, open, colors).into_any_element(),
        ]
    }

    /// To take the settings to another computer.
    fn moving(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        const NOTE: &str = "As a file, to take them to another computer";
        let buttons = div()
            .flex()
            .flex_none()
            .gap(px(4.0))
            .child(
                button("export", "Save…", colors)
                    .aria_label("Save settings and snippets to a file")
                    .on_click(cx.listener(|this, _, _, cx| this.export(cx))),
            )
            .child(
                button("import", "Load…", colors)
                    .aria_label("Load settings and snippets from a file")
                    .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
            );
        let moved = self.moved.clone();
        let moved = moved.map(|text| message("moved", text, Urgency::WhenQuiet));
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(setting(
                "Settings and snippets",
                Some(NOTE),
                buttons,
                colors,
            ))
            .children(moved.map(|moved| moved.text_color(colors.quiet)))
            .into_any_element()
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let folder = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&folder, Some(moving::NAME));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = path.await {
                let _ = this.update(cx, |this, cx| {
                    let saved = this.outside.settings_file().export(&path);
                    let text =
                        "Saved, without your folder, your command and the clipboard history.";
                    this.moved = saved.is_ok().then(|| text.into());
                    this.problem = saved.err().map(|reason| {
                        format!("The settings could not be saved to a file. {reason}")
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = files::read_text(&path, moving::MOST_BYTES);
            let moved = read.and_then(|text| Moved::read(&text));
            let asked = this.update_in(cx, |this, window, cx| match &moved {
                Ok(moved) => Some(this.ask_to_import(moved, window, cx)),
                Err(reason) => {
                    this.import_failed(reason, cx);
                    None
                }
            });
            let (Ok(Some(answer)), Ok(moved)) = (asked, moved) else {
                return;
            };
            if answer.await {
                let _ = this.update(cx, |this, cx| this.take_over(&moved, cx));
            }
        })
        .detach();
    }

    fn ask_to_import(
        &self,
        moved: &Moved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl Future<Output = bool> + use<> {
        let file = self.outside.settings_file();
        let old = SnippetFile::beside(file.path()).load().unwrap_or_default();
        let snippets = match moved.count_new(&old) {
            0 => String::new(),
            1 => " 1 snippet is added.".into(),
            count => format!(" {count} snippets are added."),
        };
        let stay = if moved.has_shortcuts_for(std::env::consts::OS) {
            ""
        } else {
            " the shortcuts, because the file is from another system,"
        };
        let detail = format!(
            "They replace the ones on this {}. Only{stay} the folder, the command and the clipboard history \
             stay as they are.{snippets} The old settings are kept in {BEFORE}.",
            words::COMPUTER
        );
        let answer = window.prompt(
            PromptLevel::Info,
            "Use the settings from this file?",
            Some(&detail),
            &[PromptButton::ok("Use Them"), PromptButton::cancel("Cancel")],
            cx,
        );
        async move { answer.await == Ok(0) }
    }

    fn import_failed(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.moved = None;
        self.problem = Some(format!("The settings could not be loaded. {reason}"));
        cx.notify();
    }

    fn take_over(&mut self, moved: &Moved, cx: &mut Context<Self>) {
        if let Err(reason) = self.outside.settings_file().import(moved) {
            return self.import_failed(&reason, cx);
        }
        self.moved = Some("Loaded. boomrust uses them now.".into());
        self.outside.send(FromWindow::SettingsChanged);
        self.hear(ToWindow::SettingsChanged, cx);
        cx.emit(Changed);
    }

    fn command(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        let command = self.settings.command.as_ref();
        let buttons = div()
            .flex()
            .flex_none()
            .gap(px(4.0))
            .children(command.map(|_| {
                button("remove-command", "Remove", colors)
                    .aria_label("Remove the command")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change(&Change::Command(None), cx);
                    }))
            }))
            .child(
                button(
                    "command",
                    if command.is_some() {
                        "Edit…"
                    } else {
                        "Set…"
                    },
                    colors,
                )
                .aria_label("Set a command")
                .on_click(cx.listener(|this, _, _, cx| this.choose_command(cx))),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(setting(
                "Run a command",
                Some(if cfg!(windows) {
                    "After each copy or save, with the picture's path as %1"
                } else {
                    "After each copy or save, with the picture's path as $1"
                }),
                buttons,
                colors,
            ))
            .children(command.map(|command| {
                words("command-text", command.clone())
                    .text_color(colors.quiet)
                    .font_family(platform::text::fixed_width())
                    .text_size(px(SMALL))
            }))
            .into_any_element()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let tabs = Tab::ALL.map(|tab| {
            let (label, name) = tab.names();
            let open = cx.listener(move |this: &mut Self, _: &(), _, cx| this.open(tab, cx));
            Choice::new(label, name, self.tab == tab, open)
        });
        let tabs = choices("Page", tabs.into(), colors);
        let mut sections = Vec::new();
        sections.extend(self.problem.clone().map(|problem| alert(problem, colors)));
        sections.extend(match self.tab {
            Tab::Areas => self.areas(colors, cx),
            Tab::Shortcuts => self
                .shortcut
                .update(cx, |field, cx| field.sections(colors, cx)),
            Tab::Captures => self.captures(colors, cx),
            Tab::General => self.general(colors, cx),
        });
        let sections = sections.into_iter();
        let sections = sections.map(|one| one.w_full().max_w(px(WIDTH))).collect();
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .px(px(24.0))
                    .pt(px(4.0))
                    .pb(px(12.0))
                    .child(tabs),
            )
            .child(
                self.sections
                    .show(sections, window, cx)
                    .px(px(24.0))
                    .pb(px(24.0)),
            )
    }
}
