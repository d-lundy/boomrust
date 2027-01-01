//! The settings window. Each change is saved at once.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, PathPromptOptions, PromptButton, PromptLevel,
    Role, Window, div, prelude::*, px,
};

use super::{
    controls::{
        BAR, Choice, Colors, Look, SMALL, Urgency, alert, button, choices, dimmed, heading,
        main_button, message, pressable, rows, setting, switch, title_bar, unavailable, words,
    },
    icons,
    keys::symbols,
    outside::Shared,
    page::Page,
    permission_field::{Kind, PermissionField},
    scene::scene,
    shortcut_field::ShortcutField,
    tools,
};
use crate::core::{
    color::ColorFormat,
    files::{self, Format},
    message::{FromWindow, ToWindow},
    moving::{self, Moved},
    request::LEGAL,
    settings::{Amount, BEFORE, Change, Settings, Switch, Tools},
    shortcut::{Keeper, Then},
    snippets::SnippetFile,
    update::{Stage, Wish},
    words,
};
use crate::platform::{self, front_window, permission};

const HIGHLIGHT: &str = "Highlight windows";
/// Where the key of a saved clipboard history is.
const KEY_STORE: &str = if cfg!(target_os = "macos") {
    "Encrypted on the disk, with the key in your Keychain"
} else if cfg!(windows) {
    "Encrypted on the disk, with a key that only your Windows account can use"
} else {
    "Encrypted on the disk, with the key in the desktop's store for passwords"
};
const HIGHLIGHT_NOTE: &str = "W turns this on and off during a capture";
const MAGNIFIER: &str = "Show the magnifier";
const MAGNIFIER_NOTE: &str = "M turns this on and off during a capture";
pub const UPDATES: &str = "Check for updates";
pub const UPDATES_NOTE: &str = "Once a day, on GitHub. Nothing about you or your pictures is sent.";

/// The pages.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Tools,
    ChangeText,
    ClipboardHistory,
    ColorPicker,
    CopyText,
    FileCheck,
    RenameFiles,
    PasswordMaker,
    Timer,
    KeepAwake,
    PortFinder,
    ConvertPictures,
    ScreenRuler,
    QuickSearch,
    TextSnippets,
    SystemMonitor,
    DrawOnScreen,
    SnapWindows,
    Recording,
    Screenshots,
    Shortcuts,
    Saving,
    General,
}

/// In the order of the list on the side: all tools together, each tool, and what is for several.
const TABS: [(Tab, &str, &str); 23] = [
    (Tab::Tools, "Tools", icons::TOOLS),
    (Tab::ChangeText, "Change Text", icons::LETTERS),
    (Tab::ClipboardHistory, "Clipboard History", icons::CLIPBOARD),
    (Tab::ColorPicker, "Color Picker", icons::PIPETTE),
    (Tab::ConvertPictures, "Convert Pictures", icons::CONVERT),
    (Tab::CopyText, "Copy Text", icons::SCAN_TEXT),
    (Tab::DrawOnScreen, "Draw on Screen", icons::DRAW),
    (Tab::FileCheck, "File Check", icons::FILE_CHECK),
    (Tab::KeepAwake, "Keep Awake", icons::COFFEE),
    (Tab::PasswordMaker, "Password Maker", icons::KEY),
    (Tab::PortFinder, "Port Finder", icons::PORT),
    (Tab::QuickSearch, "Quick Search", icons::ROCKET),
    (Tab::Recording, "Recording", icons::RECORD),
    (Tab::RenameFiles, "Rename Files", icons::RENAME),
    (Tab::ScreenRuler, "Screen Ruler", icons::RULER),
    (Tab::Screenshots, "Screenshots", icons::CAPTURE),
    (Tab::SnapWindows, "Snap Windows", icons::SNAP),
    (Tab::SystemMonitor, "System Monitor", icons::ACTIVITY),
    (Tab::TextSnippets, "Text Snippets", icons::SNIPPET),
    (Tab::Timer, "Timer", icons::TIMER),
    (Tab::Shortcuts, "Shortcuts", icons::KEYBOARD),
    (Tab::Saving, "Saving", icons::SAVE),
    (Tab::General, "General", icons::SLIDERS),
];

impl Tab {
    /// There is some room between the groups.
    fn group(self) -> u8 {
        match self {
            Self::Tools => 0,
            Self::Shortcuts | Self::Saving | Self::General => 2,
            _ => 1,
        }
    }

    /// A tool that is off has no page.
    fn is_shown(self, tools: Tools) -> bool {
        match self {
            Self::Tools | Self::General => true,
            Self::Screenshots => tools.screenshots,
            Self::Recording => tools.recording,
            Self::ColorPicker => tools.color_picker,
            Self::CopyText => tools.copy_text,
            Self::ChangeText => tools.change_text,
            Self::PortFinder => tools.port_finder,
            Self::ConvertPictures => tools.convert_pictures,
            Self::ScreenRuler => tools.screen_ruler,
            Self::QuickSearch => tools.quick_search,
            Self::TextSnippets => tools.text_snippets,
            Self::SystemMonitor => tools.system_monitor,
            Self::DrawOnScreen => tools.draw_on_screen,
            Self::SnapWindows => tools.snap_windows,
            Self::ClipboardHistory => tools.clipboard_history,
            Self::FileCheck => tools.file_check,
            Self::RenameFiles => tools.rename_files,
            Self::PasswordMaker => tools.password_maker,
            Self::Timer => tools.timer,
            Self::KeepAwake => tools.keep_awake,
            Self::Shortcuts => tools.have_shortcuts(),
            Self::Saving => tools.saves(),
        }
    }
}

pub struct SettingsWindow {
    tab: Tab,
    outside: Shared,
    settings: Settings,
    starts_at_login: bool,
    /// What is known about a newer version.
    update: Stage,
    problem: Option<String>,
    /// What happened with a file for another computer.
    moved: Option<String>,
    pub(super) shortcut: Entity<ShortcutField>,
    permission: Entity<PermissionField>,
    moving: Entity<PermissionField>,
    pub(super) page: Page,
}

impl SettingsWindow {
    /// `shows_tools` opens it with the page of the tools, whatever else there is.
    pub fn new(
        outside: Shared,
        shows_tools: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let loaded = outside.settings_file().load();
        let shortcut = cx.new(|cx| ShortcutField::new(outside.clone(), false, window, cx));
        let mut ask = |kind| cx.new(|cx| PermissionField::new(outside.clone(), kind, window, cx));
        let (permission, moving) = (ask(Kind::SeeScreen), ask(Kind::MoveWindows));
        // The list on the side marks what needs help.
        cx.observe(&shortcut, |_, _, cx| cx.notify()).detach();
        cx.observe(&permission, |_, _, cx| cx.notify()).detach();
        cx.observe(&moving, |_, _, cx| cx.notify()).detach();
        // A shortcut that can't work needs the user. Everything else starts with all tools.
        let tab = if !shows_tools && shortcut.read(cx).needs_help() {
            Tab::Shortcuts
        } else {
            Tab::Tools
        };
        Self {
            tab,
            settings: loaded.settings,
            problem: loaded.problem,
            moved: None,
            starts_at_login: outside.starts_at_login(),
            update: Stage::Quiet,
            shortcut,
            permission,
            moving,
            outside,
            page: Page::new(window, cx),
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        if message == ToWindow::SettingsChanged {
            let loaded = self.outside.settings_file().load();
            self.settings = loaded.settings;
            self.problem = loaded.problem;
            return self.follow_tools(cx);
        }
        if message == ToWindow::ShowTools {
            return self.open(Tab::Tools, cx);
        }
        if let ToWindow::Update(stage) = message {
            self.update = stage;
            cx.notify();
            return;
        }
        if matches!(message, ToWindow::ShortcutFailed(..)) {
            self.open(Tab::Shortcuts, cx);
        }
        self.shortcut
            .update(cx, |field, cx| field.hear(message, cx));
    }

    /// A tool was turned on or off, perhaps.
    fn follow_tools(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        self.shortcut
            .update(cx, |field, cx| field.follow(&settings, cx));
        if !self.tab.is_shown(settings.tools()) {
            self.open(Tab::Tools, cx);
        }
        cx.notify();
    }

    fn open(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.page.to_top();
        }
        cx.notify();
    }

    /// The list of pages. The three buttons of the window are above it.
    fn side(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let tools = self.settings.tools();
        let shown = TABS.iter().filter(|(tab, ..)| tab.is_shown(tools));
        let mut last = Tab::Tools;
        let items = shown.map(|&(tab, name, shape)| {
            let starts_group = tab.group() != std::mem::replace(&mut last, tab).group();
            let chosen = self.tab == tab;
            let needs_help = match tab {
                Tab::Shortcuts => self.shortcut.read(cx).needs_help(),
                Tab::SnapWindows => self.moving.read(cx).needs_help(),
                Tab::General => tools.use_screen() && self.permission.read(cx).needs_help(),
                _ => false,
            };
            let has_update = tab == Tab::General && matches!(self.update, Stage::Found(..));
            let look = if chosen { Look::Chosen } else { Look::Bare };
            let item = pressable(name, name, look, colors);
            let colors = colors.on_marked(chosen);
            let color = if chosen { colors.focus } else { colors.quiet };
            item.role(Role::Tab)
                .aria_selected(chosen)
                .when(has_update, |item| {
                    item.aria_description("There is a newer version")
                })
                .when(needs_help, |item| item.aria_description("Needs your help"))
                .when(starts_group, |item| item.mt(px(16.0)))
                .px(px(6.0))
                .gap(px(8.0))
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| this.open(tab, cx)))
                .child(icons::icon(shape, color))
                .child(
                    div()
                        .flex_1()
                        .when(chosen, |name| name.font_weight(FontWeight::SEMIBOLD))
                        .child(name),
                )
                .when(needs_help || has_update, |item| {
                    let color = if needs_help {
                        colors.error
                    } else {
                        colors.focus
                    };
                    item.child(div().size(px(8.0)).mr(px(4.0)).rounded_full().bg(color))
                })
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(188.0))
            .border_r_1()
            .border_color(colors.line)
            .child(title_bar().h(px(BAR)))
            .child(
                div()
                    .id("pages")
                    .role(Role::TabList)
                    .aria_label("Pages")
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .px(px(8.0))
                    .children(items),
            )
    }

    fn change(&mut self, change: &Change, cx: &mut Context<Self>) {
        match self.outside.settings_file().save(change) {
            Ok(()) => {
                self.settings.apply(change);
                // The menu shows switches too, and tools, the Dock icon and the log start at once.
                if matches!(change, Change::Switch(..) | Change::Amount(..)) {
                    self.outside.send(FromWindow::SettingsChanged);
                }
                // A bad value in the file stays bad until the user changes that one.
                self.problem = self.outside.settings_file().load().problem;
                self.follow_tools(cx);
                // What it needs from the user is there, and why.
                if *change == Change::Switch(Switch::SnapWindows, true) {
                    self.open(Tab::SnapWindows, cx);
                }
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

    fn step_until(&mut self, minutes: i16, cx: &mut Context<Self>) {
        let clock = self.settings.awake_until.step(minutes);
        self.change(&Change::AwakeUntil(clock), cx);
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
                "boomrust {version} is ready. It starts when nothing is open except Settings: no \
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

    /// The settings file, the log and the license.
    fn about(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
            self.moving(colors, cx),
            words("legal", LEGAL)
                .text_color(colors.quiet)
                .into_any_element(),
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

    /// How to start and stop a recording.
    fn recording_help(&self) -> String {
        let start = if self.outside.has_tray() {
            format!("Record in the {}", words::TRAY_MENU)
        } else {
            "the command “boomrust record”".into()
        };
        let capture = if self.settings.screenshots {
            format!(
                " During a capture, {}R records the selection, and a capture shortcut stops the \
                 recording.",
                words::COMMAND
            )
        } else {
            String::new()
        };
        format!(
            "{start} starts and stops a recording. So does a shortcut of its own, which you can set \
             under Shortcuts.{capture}"
        )
    }

    /// How a color is copied, and how to pick one.
    fn color_picker(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let format = self.settings.color_format;
        let formats = ColorFormat::ALL.map(|one| {
            Choice::new(
                one.name(),
                one.name(),
                format == one,
                cx.listener(move |this, _, _, cx| this.change(&Change::ColorFormat(one), cx)),
            )
        });
        let example = format!("Blue is {}", format.write([0, 0, 255]));
        let mut all = vec![
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(setting(
                    "Copy colors as",
                    None,
                    choices("Copy colors as", formats.into(), colors),
                    colors,
                ))
                .child(words("color-example", example).text_color(colors.quiet))
                .into_any_element(),
        ];
        all.extend(self.confirmations("Say when it is done", colors, cx));
        let mut help = self.how_to_start("Pick a Color", "color");
        help.push_str(" Then click the color. Esc cancels.");
        if self.settings.screenshots {
            help.push_str(" During a capture, C copies the color under the pointer, too.");
        }
        let help = words("color-help", help).text_color(colors.quiet);
        let mut sections: Vec<_> = rows(all, colors).collect();
        sections.push(div().pt(px(12.0)).child(help));
        sections
    }

    /// What the ruler counts, and how to use it.
    fn screen_ruler(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        const NAME: &str = "Count as apps and web pages do";
        const NOTE: &str = "On a sharp display, they count several pixels as one";
        let mut all = vec![self.switch(Switch::RulerPoints, NAME, Some(NOTE), colors, cx)];
        all.extend(self.confirmations("Say when it is done", colors, cx));
        let mut help = self.how_to_start("Measure the Screen", "measure");
        help.push_str(
            " Lines go from the pointer to where the color changes. Click to copy the size, or drag over \
             something to measure that. Esc cancels.",
        );
        let help = words("ruler-help", help).text_color(colors.quiet);
        let mut sections: Vec<_> = rows(all, colors).collect();
        sections.push(div().pt(px(12.0)).child(help));
        sections
    }

    /// How to copy text, and what is missing for it.
    fn copy_text(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let mut sections: Vec<_> = rows(
            self.confirmations("Say when it is done", colors, cx)
                .into_iter()
                .collect(),
            colors,
        )
        .collect();
        let mut help = self.how_to_start("Copy Text from Screen", "text");
        help.push_str(
            " Then drag over the text, or click a window. If there is a QR code, what it says is \
             copied. boomrust never opens a link from it.",
        );
        let above = if sections.is_empty() { 0.0 } else { 12.0 };
        let help = words("text-help", help).text_color(colors.quiet);
        sections.push(div().pt(px(above)).child(help));
        let problem = self.outside.text_problem();
        sections.extend(problem.map(|problem| alert(problem.into(), colors).pt(px(12.0))));
        sections
    }

    /// It has nothing to set.
    fn change_text(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Change Copied Text", "change");
        let help = format!(
            "Copy some text first. {start} Then choose what to do, and see the new text at once. {} \
             copies it, and you paste it where you want.",
            symbols("enter")
        );
        let secrets =
            "What a password manager marks as secret is left alone. Nothing leaves this computer.";
        explain(
            [("change-help", help), ("change-secrets", secrets.into())],
            colors,
        )
    }

    /// It has nothing to set.
    fn system_monitor(&self, colors: Colors) -> Div {
        let start = self.how_to_start("System Monitor", "monitor");
        let help = format!(
            "{start} It shows how busy the processor, the memory, the disk and the network are, and which \
             programs use most."
        );
        let limits = "boomrust looks every two seconds, only while the window is open. It keeps and sends \
                      nothing.";
        explain(
            [("monitor-help", help), ("monitor-limits", limits.into())],
            colors,
        )
    }

    /// The buttons on the screen have what can be set.
    fn draw_on_screen(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Draw on Screen", "draw");
        let help = format!(
            "{start} Then draw with the mouse, over everything. Whoever sees your screen in a call or in a \
             recording sees it too. Hold Shift for a straight line or a square."
        );
        let end = format!(
            "{} ends it and takes everything away. So do the button Done and whatever you started it with.",
            symbols("escape")
        );
        explain([("draw-help", help), ("draw-end", end)], colors)
    }

    /// Its window has what can be set.
    fn text_snippets(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Text Snippets", "snippets");
        let help = format!(
            "{start} Choose a text and press {}: it is on the clipboard then, and you can paste it. \
             {{date}}, {{time}} and {{clipboard}} in a snippet are filled in.",
            symbols("enter")
        );
        let file = SnippetFile::beside(self.outside.settings_file().path());
        let private = format!(
            "They are in a file that you can read and copy: {}. Don't save passwords there.",
            file.path().display()
        );
        explain(
            [("snippets-help", help), ("snippets-file", private)],
            colors,
        )
    }

    /// It has nothing to set.
    fn quick_search(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Quick Search", "search");
        let help = format!(
            "{start} Type the beginning of a name, or only the first letters of its words, and press {}. It \
             finds your programs and the tools of boomrust that are on. It also calculates, for example \
             “(12 + 8) * 3”, “5 km in miles” or “days until 24 dec”.",
            symbols("enter")
        );
        let private = "What you type stays in the window. boomrust does not remember it, and looks for \
                       programs only while the window is open.";
        explain(
            [("search-help", help), ("search-private", private.into())],
            colors,
        )
    }

    /// Its window has what can be set.
    fn convert_pictures(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Convert Pictures", "convert");
        let help = format!(
            "{start} Drop pictures on the window, and choose a format and a size. The new files are next to \
             the old ones, which stay as they are."
        );
        let private =
            "Nothing leaves this computer. The new files don't say where a photo was taken.";
        explain(
            [("convert-help", help), ("convert-private", private.into())],
            colors,
        )
    }

    /// It has nothing to set either.
    fn port_finder(&self, colors: Colors) -> Div {
        let start = self.how_to_start("Open Ports", "ports");
        let help = format!(
            "{start} Type a port, such as 3000, or the name of a program. {} copies the address, and {} \
             ends the program.",
            symbols("enter"),
            symbols("cmd-backspace")
        );
        let limits = "It shows TCP ports on which programs wait for others. boomrust looks only while the \
                      window is open, and sends nothing.";
        explain(
            [("ports-help", help), ("ports-limits", limits.into())],
            colors,
        )
    }

    /// How much is kept and for how long, and what never is.
    fn clipboard_history(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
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
            setting(name, note, choices(name, all.into(), colors), colors).into_any_element()
        };
        let mut all = vec![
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
        ];
        const SAVE: &str = "Keep after quitting";
        let problem = self.outside.save_history_problem();
        all.push(match problem {
            // There is nothing to switch.
            Some(reason) => unavailable(SAVE, reason, colors).into_any_element(),
            None => self.switch(Switch::SaveHistory, SAVE, Some(KEY_STORE), colors, cx),
        });
        all.push(self.switch(
            Switch::CleanLinks,
            "Clean links",
            Some("Copies links from here without tracking, such as utm_source"),
            colors,
            cx,
        ));
        let mut sections: Vec<_> = rows(all, colors).collect();
        sections.extend(
            self.outside
                .history_advice()
                .map(|advice| alert(advice.into(), colors).pt(px(12.0))),
        );
        let start = self.how_to_start("Clipboard History", "history");
        let keys = format!(
            "{start} {} copies an entry again, and you paste it where you want.",
            symbols("enter")
        );
        let privacy = if self.settings.save_history && problem.is_none() {
            "Turning off Keep after quitting deletes what was saved. Turning off the tool forgets \
             everything. Nothing leaves this computer."
        } else {
            "Everything is forgotten when you quit boomrust. Until then, text stays in memory, and \
             pictures are encrypted on the disk. Nothing leaves this computer."
        };
        let secrets = "What a password manager marks as secret is never kept. Not every program does that, so \
                       remove anything that you do not want here.";
        for (id, text) in [
            ("history-help", keys.as_str()),
            ("history-privacy", privacy),
            ("history-secrets", secrets),
        ] {
            let text = words(id, text.to_owned()).text_color(colors.quiet);
            sections.push(div().pt(px(12.0)).child(text));
        }
        sections
    }

    fn snap_windows(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let has_keys = self.settings.snap_shortcuts.iter().any(Option::is_some);
        let start = if has_keys {
            "Press your keys, and the window in front moves. It can"
        } else {
            "Choose your own keys for the places that you need. There are none at first. The window in front can"
        };
        let help = format!(
            "{start} go to a half or a quarter of the screen, fill it or go to its middle. The same keys \
             again take it to the next display."
        );
        let back = "“Put the window back” takes it to where it was. Full-screen windows stay where they are, and \
                    a window that has only one size keeps it.";
        // Only one button at a time should stand out.
        let is_next = !has_keys && !self.moving.read(cx).needs_help();
        let button = if is_next { main_button } else { button };
        let keys = button("snap-keys", "Choose Keys", colors)
            .on_click(cx.listener(|this, _, _, cx| this.open(Tab::Shortcuts, cx)));
        let mut sections = Vec::new();
        if front_window::needs_permission() {
            sections.push(
                div()
                    .pb(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(heading("Accessibility permission"))
                    .child(self.moving.clone()),
            );
        }
        sections.push(explain(
            [("snap-help", help), ("snap-back", back.into())],
            colors,
        ));
        sections.push(div().flex().child(keys));
        sections
    }

    /// Its window has what can be set.
    fn password_maker(&self, colors: Colors) -> Div {
        let start = if self.outside.has_tray() {
            format!("Choose Make a Password in the {}.", words::TRAY_MENU)
        } else {
            "Use the command “boomrust password”.".into()
        };
        let help = format!(
            "{start} Choose how long it should be and what should be in it, and press {}: it is on the clipboard \
             then.",
            symbols("enter")
        );
        let private = "boomrust keeps no password, so save it where you need it. It is marked as a secret on the \
                       clipboard, so that clipboard histories leave it out.";
        explain(
            [
                ("password-help", help),
                ("password-private", private.into()),
            ],
            colors,
        )
    }

    /// It has nothing to set.
    fn rename_files(&self, colors: Colors) -> Div {
        let start = if self.outside.has_tray() {
            format!("Choose Rename Files in the {}.", words::TRAY_MENU)
        } else {
            "Use the command “boomrust rename”.".into()
        };
        let help = format!(
            "{start} Drop files on the window and choose what to change. You see the old and the new names next \
             to each other."
        );
        let safe = "Nothing changes before you press Rename, no file is ever replaced, and Undo gives the old \
                    names back until you close the window.";
        explain(
            [("rename-help", help), ("rename-safe", safe.into())],
            colors,
        )
    }

    /// It has nothing to set.
    fn file_check(&self, colors: Colors) -> Div {
        let start = if self.outside.has_tray() {
            format!("Choose Check a File in the {}.", words::TRAY_MENU)
        } else {
            "Use the command “boomrust check”.".into()
        };
        let help = format!(
            "{start} Drop a file that you downloaded, and paste the SHA-256 from its web page: you see \
             whether it is complete and unchanged."
        );
        let limits = "This is only as safe as the page with the SHA-256. The file is only read, and \
                      nothing leaves this computer.";
        explain(
            [("check-help", help), ("check-limits", limits.into())],
            colors,
        )
    }

    /// How to keep the computer awake, and what ends it.
    fn keep_awake(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        const NAME: &str = "Let the display turn off";
        const NOTE: &str = "Only the computer stays awake";
        let clock = self.settings.awake_until;
        let steps = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .child(
                button("earlier", "−", colors)
                    .aria_label("Earlier")
                    .on_click(cx.listener(|this, _, _, cx| this.step_until(-30, cx))),
            )
            .child(
                words("until", clock.to_string())
                    .aria_value(format!("Until {clock}"))
                    .min_w(px(48.0))
                    .text_center(),
            )
            .child(
                button("later", "+", colors)
                    .aria_label("Later")
                    .on_click(cx.listener(|this, _, _, cx| this.step_until(30, cx))),
            );
        let mut all = vec![];
        // Only the menu offers it. The command takes any time.
        if self.outside.has_tray() {
            all.push(setting("Time of day in the menu", None, steps, colors).into_any_element());
        }
        all.push(self.switch(Switch::DisplaySleeps, NAME, Some(NOTE), colors, cx));
        all.extend(self.confirmations("Say when it starts and stops", colors, cx));
        let computer = words::COMPUTER;
        let start = if self.outside.has_tray() {
            format!(
                "Choose Keep Awake in the {}, and for how long. ",
                words::TRAY_MENU
            )
        } else {
            "Use the command “boomrust awake”, with “1h”, “2h” or “18:00” for a set time. Without one, the same \
             command stops it. "
                .into()
        };
        let help = format!(
            "{start}It also ends when you quit boomrust. A laptop still goes to sleep when you close it, \
             and so does this {computer} when you send it to sleep."
        );
        let help = words("awake-help", help).text_color(colors.quiet);
        let mut sections: Vec<_> = rows(all, colors).collect();
        sections.push(div().pt(px(12.0)).child(help));
        sections
    }

    /// How to start a timer, and what happens at its end.
    fn timer(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        let all = self.confirmations("Say when it starts and stops", colors, cx);
        let mut sections: Vec<_> = rows(all.into_iter().collect(), colors).collect();
        let start = if self.outside.has_tray() {
            format!(
                "Choose Timer in the {}, and for how long. ",
                words::TRAY_MENU
            )
        } else {
            String::new()
        };
        let search = if self.settings.quick_search {
            " In Quick Search, type “timer 25”."
        } else {
            ""
        };
        let help = format!(
            "{start}The command “boomrust timer 25m” takes any time up to a day, also “90s” and “1h30m”.{search}"
        );
        let end = format!(
            "When the time is up, you hear a sound, and a message stays until you close it. If this {} is \
             asleep then, it comes as soon as it wakes up. The timer ends when you quit boomrust.",
            words::COMPUTER
        );
        let texts = explain([("timer-help", help), ("timer-end", end)], colors);
        sections.push(texts.pt(px(12.0)));
        sections
    }

    /// For tools that save nothing. With others, this is on the page for saving, and counts for all.
    fn confirmations(
        &self,
        name: &'static str,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_here = !self.settings.tools().saves();
        is_here.then(|| self.switch(Switch::Confirmations, name, None, colors, cx))
    }

    fn how_to_start(&self, entry: &str, command: &str) -> String {
        let start = if self.outside.has_tray() {
            format!("Choose {entry} in the {}", words::TRAY_MENU)
        } else {
            format!("Use the command “boomrust {command}”")
        };
        format!("{start}, or set a shortcut under Shortcuts.")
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

/// Quiet paragraphs, for a tool that has nothing to set.
fn explain(all: [(&'static str, String); 2], colors: Colors) -> Div {
    div().children(all.map(|(id, text)| {
        div()
            .pb(px(12.0))
            .child(words(id, text).text_color(colors.quiet))
    }))
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let login = self.starts_at_login;
        let mut sections = Vec::new();
        sections.extend(self.problem.clone().map(|problem| alert(problem, colors)));
        match self.tab {
            Tab::Tools => {
                sections.push(tools::list(
                    &self.settings,
                    |tool| self.outside.tool_problem(tool),
                    false,
                    colors,
                    |tool| self.shortcut.read(cx).keys(tool),
                    |tool, on| {
                        cx.listener(move |this, _, _, cx| {
                            this.change(&Change::Switch(tool, on), cx)
                        })
                    },
                ));
                sections.push(
                    div().pt(px(12.0)).child(
                        words(
                            "tools-note",
                            "A tool that is off is not in the menu and has no shortcut, and nothing \
                             of it runs. Its settings are kept.",
                        )
                        .text_color(colors.quiet),
                    ),
                );
            }
            Tab::Screenshots => {
                let mut all = self.capture(colors, cx);
                // On Wayland, no program knows where the others have their windows.
                let sees_windows = self.shortcut.read(cx).keeper() == Keeper::Boomrust;
                let mut shown = self.settings.clone();
                shown.highlight_windows &= sees_windows;
                sections.push(div().pb(px(16.0)).child(scene(&shown, colors)));
                let mut row = |which, label, note| self.switch(which, label, note, colors, cx);
                all.extend(
                    sees_windows
                        .then(|| row(Switch::HighlightWindows, HIGHLIGHT, Some(HIGHLIGHT_NOTE))),
                );
                all.extend([
                    row(Switch::Magnifier, MAGNIFIER, Some(MAGNIFIER_NOTE)),
                    row(Switch::Pointer, "Include the mouse pointer", None),
                    row(Switch::IconButtons, "Show the buttons as icons", None),
                    row(
                        Switch::Scrolling,
                        "Scrolling capture",
                        Some("A button that captures a whole page while you scroll down in it"),
                    ),
                    row(
                        Switch::RecentCaptures,
                        "Keep recent captures",
                        Some("The last 20, encrypted, until boomrust quits"),
                    ),
                    row(
                        Switch::ListCaptures,
                        "List saved captures",
                        Some("The main window shows what you saved. Turning this off clears the list, and the files stay."),
                    ),
                ]);
                sections.extend(rows(all, colors));
                sections.extend((!sees_windows).then(|| {
                    let click = "On Wayland, no app can see where other windows are. So a click \
                                 captures the whole display.";
                    let scales = "GNOME gives apps one picture of all displays. If they have \
                                  different scales, captures of the coarser one are a little soft.";
                    let is_soft = self.outside.has_one_picture() && cx.displays().len() > 1;
                    let text = match is_soft {
                        true => format!("{click} {scales}"),
                        false => click.into(),
                    };
                    div()
                        .pt(px(12.0))
                        .child(words("wayland-note", text).text_color(colors.quiet))
                }));
            }
            Tab::Shortcuts => sections.push(div().child(self.shortcut.clone())),
            Tab::Saving => {
                sections.extend(rows(self.saving(colors, cx), colors));
                let has_pictures = self.settings.screenshots;
                sections.push(
                    div()
                        .pt(px(24.0))
                        .pb(px(8.0))
                        .child(heading(if has_pictures {
                            "After a copy or save"
                        } else {
                            "After saving"
                        })),
                );
                let mut all = vec![
                    self.switch(
                        Switch::Confirmations,
                        "Say when it is done",
                        None,
                        colors,
                        cx,
                    ),
                    self.switch(Switch::Sounds, "Play a sound", None, colors, cx),
                ];
                if has_pictures {
                    all.push(self.command(colors, cx));
                }
                sections.extend(rows(all, colors));
            }
            Tab::Recording => {
                let mut all = vec![
                    self.switch(
                        Switch::RecordSound,
                        "Record the computer's sound",
                        None,
                        colors,
                        cx,
                    ),
                    self.switch(
                        Switch::RecordMicrophone,
                        "Record the microphone",
                        cfg!(target_os = "macos")
                            .then_some("macOS asks for permission the first time"),
                        colors,
                        cx,
                    ),
                ];
                // They are for selecting an area, so they are also here if nowhere else.
                if !self.settings.screenshots {
                    if self.shortcut.read(cx).keeper() == Keeper::Boomrust {
                        all.push(self.switch(
                            Switch::HighlightWindows,
                            HIGHLIGHT,
                            Some(HIGHLIGHT_NOTE),
                            colors,
                            cx,
                        ));
                    }
                    all.push(self.switch(
                        Switch::Magnifier,
                        MAGNIFIER,
                        Some(MAGNIFIER_NOTE),
                        colors,
                        cx,
                    ));
                }
                sections.extend(rows(all, colors));
                sections.push(div().pt(px(12.0)).child(
                    words("recording-help", self.recording_help()).text_color(colors.quiet),
                ));
                if self.outside.asks_for_display() {
                    sections.push(
                        div().pt(px(12.0)).child(
                            words(
                                "recording-display",
                                "The first time, your desktop asks which display boomrust may \
                                 record. Choose the one with your selection. boomrust cuts the \
                                 selection out."
                                    .to_string(),
                            )
                            .text_color(colors.quiet),
                        ),
                    );
                }
            }
            Tab::ColorPicker => sections.extend(self.color_picker(colors, cx)),
            Tab::ChangeText => sections.push(self.change_text(colors)),
            Tab::PortFinder => sections.push(self.port_finder(colors)),
            Tab::ConvertPictures => sections.push(self.convert_pictures(colors)),
            Tab::QuickSearch => sections.push(self.quick_search(colors)),
            Tab::TextSnippets => sections.push(self.text_snippets(colors)),
            Tab::SystemMonitor => sections.push(self.system_monitor(colors)),
            Tab::DrawOnScreen => sections.push(self.draw_on_screen(colors)),
            Tab::SnapWindows => sections.extend(self.snap_windows(colors, cx)),
            Tab::ScreenRuler => sections.extend(self.screen_ruler(colors, cx)),
            Tab::CopyText => sections.extend(self.copy_text(colors, cx)),
            Tab::ClipboardHistory => sections.extend(self.clipboard_history(colors, cx)),
            Tab::FileCheck => sections.push(self.file_check(colors)),
            Tab::RenameFiles => sections.push(self.rename_files(colors)),
            Tab::PasswordMaker => sections.push(self.password_maker(colors)),
            Tab::Timer => sections.extend(self.timer(colors, cx)),
            Tab::KeepAwake => sections.extend(self.keep_awake(colors, cx)),
            Tab::General => {
                let mut all = vec![
                    switch("login", "Start at login", None, login, colors)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_login(!login, cx)))
                        .into_any_element(),
                ];
                if cfg!(target_os = "macos") {
                    all.push(self.switch(Switch::DockIcon, "Show in the Dock", None, colors, cx));
                }
                if self.outside.has_updates() {
                    all.push(self.switch(Switch::Updates, UPDATES, Some(UPDATES_NOTE), colors, cx));
                }
                all.push(self.version(colors, cx));
                all.extend(self.about(colors, cx));
                if permission::is_needed() && self.settings.tools().use_screen() {
                    sections.push(
                        div()
                            .pb(px(24.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(heading(if cfg!(target_os = "linux") {
                                "Permission to take screenshots"
                            } else {
                                "Screen Recording permission"
                            }))
                            .child(self.permission.clone()),
                    );
                }
                sections.extend(rows(all, colors));
            }
        }
        let title = TABS.iter().find(|(tab, ..)| *tab == self.tab);
        let title = title.map_or("", |(_, name, _)| name);
        let side = self.side(colors, cx);
        self.page
            .show(title, colors, Some(side), sections, None, window, cx)
    }
}
