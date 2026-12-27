//! The menu bar icon and its menu.

use std::cell::Cell;

use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
    },
};

use crate::core::{
    recording::time_text,
    settings::{Settings, Switch, Tools},
    update::Stage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Capture,
    CaptureIn(u32),
    /// Also stops a recording.
    Record,
    PickColor,
    CopyText,
    OpenImage,
    EditClipboard,
    ShowLastSaved,
    /// Takes all pinned pictures away.
    ClosePins,
    /// The settings, with the page of the tools.
    Tools,
    Settings,
    /// Gets the newer version that was found.
    Update,
    Quit,
    /// Turns this off if it is on, and the other way around.
    Switch(Switch),
}

/// What people change often enough to have it here too.
const SWITCHES: [(Switch, &str); 5] = [
    (Switch::HighlightWindows, "Highlight Windows"),
    (Switch::Magnifier, "Show Magnifier"),
    (Switch::Pointer, "Include Mouse Pointer"),
    (Switch::Confirmations, "Confirm Copies and Saves"),
    (Switch::Sounds, "Play Sound"),
];

pub struct Tray {
    icon: TrayIcon,
    capture: MenuItem,
    later: Submenu,
    record: MenuItem,
    pick_color: MenuItem,
    copy_text: MenuItem,
    open: MenuItem,
    clipboard: MenuItem,
    last_saved: MenuItem,
    close_pins: MenuItem,
    options: Submenu,
    switches: [CheckMenuItem; 5],
    tools: MenuItem,
    settings: MenuItem,
    quit: MenuItem,
    menu: Menu,
    /// Only in the menu while there is something to say.
    update: MenuItem,
    has_update: Cell<bool>,
}

impl Tray {
    /// `run` is called on the main thread.
    pub fn new(run: fn(Command)) -> Result<Self, String> {
        let item = |title: &str| MenuItem::new(title, true, None);
        let capture = item("Capture");
        let delays = [3, 5, 10].map(|seconds| (item(&format!("{seconds} Seconds")), seconds));
        let open = item("Open Image…");
        let clipboard = item("Edit Clipboard Image");
        let last_saved = MenuItem::new("Show Last Saved File", false, None);
        let close_pins = MenuItem::new("Close Pinned Pictures", false, None);
        let record = item("Record");
        let pick_color = item("Pick a Color");
        let copy_text = item("Copy Text from Screen");
        let tools = item("Tools…");
        let settings = item("Settings…");
        let quit = item("Quit boomrust");
        let update = item("");
        let switches = SWITCHES.map(|(_, title)| CheckMenuItem::new(title, true, false, None));

        let mut commands: Vec<(MenuId, Command)> = vec![
            (capture.id().clone(), Command::Capture),
            (record.id().clone(), Command::Record),
            (pick_color.id().clone(), Command::PickColor),
            (copy_text.id().clone(), Command::CopyText),
            (open.id().clone(), Command::OpenImage),
            (clipboard.id().clone(), Command::EditClipboard),
            (last_saved.id().clone(), Command::ShowLastSaved),
            (close_pins.id().clone(), Command::ClosePins),
            (tools.id().clone(), Command::Tools),
            (settings.id().clone(), Command::Settings),
            (update.id().clone(), Command::Update),
            (quit.id().clone(), Command::Quit),
        ];
        commands.extend(
            delays
                .iter()
                .map(|(item, seconds)| (item.id().clone(), Command::CaptureIn(*seconds))),
        );

        commands.extend(
            switches
                .iter()
                .zip(SWITCHES)
                .map(|(item, (switch, _))| (item.id().clone(), Command::Switch(switch))),
        );

        let build = || -> tray_icon::menu::Result<(Submenu, Submenu)> {
            let later = Submenu::with_items(
                "Capture After",
                true,
                &[&delays[0].0, &delays[1].0, &delays[2].0],
            )?;
            let options = Submenu::new("Options", true);
            for item in &switches {
                options.append(item)?;
            }
            Ok((later, options))
        };
        let (later, options) = build().map_err(|_| refused())?;
        let menu = Menu::new();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if let Some((_, command)) = commands.iter().find(|(id, _)| *id == event.id) {
                run(*command);
            }
        })));

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_icon_templated(icon())
            .with_tooltip("boomrust")
            .build()
            .map_err(|_| refused())?;
        Ok(Self {
            icon,
            capture,
            later,
            record,
            pick_color,
            copy_text,
            open,
            clipboard,
            last_saved,
            close_pins,
            options,
            switches,
            tools,
            settings,
            quit,
            menu,
            update,
            has_update: Cell::new(false),
        })
    }

    /// Shows how long a recording has been running, or that there is none.
    pub fn show_recording(&self, seconds: Option<u64>) {
        let time = seconds.map(|seconds| format!("● {}", time_text(seconds)));
        let is_recording = time.is_some();
        self.icon.set_title(Some(time.unwrap_or_default()));
        self.record.set_text(if is_recording {
            "Stop Recording"
        } else {
            "Record"
        });
        self.capture.set_enabled(!is_recording);
        self.later.set_enabled(!is_recording);
    }

    /// Fills the menu with what the tools that are on can do.
    pub fn show_tools(&self, tools: Tools) {
        while self.menu.remove_at(0).is_some() {}
        let line = PredefinedMenuItem::separator;
        let (after_tools, after_pictures) = (line(), line());
        let last = line();
        let mut items: Vec<&dyn IsMenuItem> = Vec::new();
        if self.has_update.get() {
            items.push(&self.update);
        }
        if tools.screenshots {
            items.extend([&self.capture as &dyn IsMenuItem, &self.later]);
        }
        if tools.recording {
            items.push(&self.record);
        }
        if tools.color_picker {
            items.push(&self.pick_color);
        }
        if tools.copy_text {
            items.push(&self.copy_text);
        }
        if tools.any() {
            items.push(&after_tools);
        }
        if tools.screenshots {
            items.extend([&self.open as &dyn IsMenuItem, &self.clipboard]);
        }
        if tools.saves() {
            items.push(&self.last_saved);
        }
        if tools.screenshots {
            items.push(&self.close_pins);
        }
        if tools.saves() {
            items.push(&after_pictures);
        }
        if tools.screenshots {
            items.push(&self.options);
        }
        items.extend([
            &self.tools as &dyn IsMenuItem,
            &self.settings,
            &last,
            &self.quit,
        ]);
        // Settings can still be reached by opening boomrust again.
        let _ = self.menu.append_items(&items);
    }

    /// Checks what is on.
    pub fn show_switches(&self, settings: &Settings) {
        for (item, (switch, _)) in self.switches.iter().zip(SWITCHES) {
            item.set_checked(settings.is_on(switch));
        }
    }

    /// Tells about a newer version, at the top of the menu.
    pub fn show_update(&self, stage: &Stage) {
        let line = stage.menu_line();
        if let Some((text, is_usable)) = &line {
            self.update.set_text(text);
            self.update.set_enabled(*is_usable);
        }
        let is_needed = line.is_some();
        if self.has_update.replace(is_needed) != is_needed {
            // Without it, Settings still tells.
            let _ = match is_needed {
                true => self.menu.insert(&self.update, 0),
                false => self.menu.remove(&self.update),
            };
        }
    }

    pub fn enable_close_pins(&self, on: bool) {
        self.close_pins.set_enabled(on);
    }

    pub fn enable_last_saved(&self) {
        self.last_saved.set_enabled(true);
    }
}

fn refused() -> String {
    "macOS did not accept the menu bar icon.".into()
}

/// boomrust's mark, the same as in the app icon.
/// macOS uses only the opacity and picks the color.
fn icon() -> Icon {
    const SIZE: u32 = 36;
    let rgba = crate::core::mark::draw(SIZE)
        .into_iter()
        .flat_map(|alpha| [0, 0, 0, alpha])
        .collect();
    Icon::from_rgba(rgba, SIZE, SIZE).expect("the icon has the size it says")
}
