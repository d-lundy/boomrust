//! The menu bar icon and its menu.

use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
    time::SystemTime,
};

use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSMenuDidBeginTrackingNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{
        CheckMenuItem, Icon as Square, IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem,
        PredefinedMenuItem, Submenu,
    },
};

use crate::core::{
    awake::{self, Awake, Length, Wish},
    color::{Lines, Picked, swatch},
    mark,
    recording::time_text,
    settings::{Settings, Switch, Tools},
    timer::{self, Span, Timer},
    update::Stage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Capture,
    CaptureIn(u32),
    /// Also stops a recording.
    Record,
    PickColor,
    /// Copies one of the last colors again.
    CopyColor(usize),
    /// Copies the contrast of the last two colors.
    CopyContrast,
    /// Measures something on the screen.
    Measure,
    CopyText,
    /// Changes the text on the clipboard.
    ChangeText,
    /// Shows which programs have a port open.
    Ports,
    /// Gives files new names.
    Rename,
    /// Makes a password.
    Password,
    /// Starts a timer, or stops it.
    Timer(timer::Wish),
    /// Saves pictures in another format or size.
    Convert,
    /// Finds a program and starts it.
    Search,
    /// Shows saved texts.
    Snippets,
    /// Shows what the computer is busy with.
    Monitor,
    /// Draws on the screen, or ends it.
    Draw,
    /// Shows what was copied before.
    History,
    /// Shows the last captures.
    Recent,
    Trim,
    ClearHistory,
    Awake(Wish),
    /// Until the time of day from the settings.
    AwakeUntil,
    OpenImage,
    EditClipboard,
    ShowLastSaved,
    /// Takes all pinned pictures away.
    ClosePins,
    /// The settings, with the page of the tools.
    Tools,
    /// The main window.
    Home,
    Settings,
    /// Gets the newer version that was found.
    Update,
    Quit,
    /// Turns this off if it is on, and the other way around.
    Switch(Switch),
}

const DRAW: &str = "Draw on Screen";
const STOP_DRAWING: &str = "Stop Drawing";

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
    delays: [MenuItem; 3],
    record: MenuItem,
    pick_color: MenuItem,
    copy_text: MenuItem,
    change_text: MenuItem,
    ports: MenuItem,
    rename: MenuItem,
    password: MenuItem,
    convert: MenuItem,
    search: MenuItem,
    snippets: MenuItem,
    monitor: MenuItem,
    draw: MenuItem,
    measure: MenuItem,
    history: MenuItem,
    recent: MenuItem,
    clear_history: MenuItem,
    last_colors: Submenu,
    /// All that can be needed. Only those with a color are in the menu.
    colors: [IconMenuItem; Picked::IN_MENU],
    contrast: MenuItem,
    keep_awake: Running,
    awake_until: MenuItem,
    timer: Running,
    trim: MenuItem,
    last_saved: MenuItem,
    close_pins: MenuItem,
    /// What there is for screenshots besides capturing.
    more: Submenu,
    switches: [CheckMenuItem; 5],
    home: MenuItem,
    tools: MenuItem,
    settings: MenuItem,
    quit: MenuItem,
    menu: Menu,
    /// Only in the menu while there is something to say.
    update: MenuItem,
    has_update: Cell<bool>,
}

/// The menu of something that runs for a while. Meanwhile, it can be stopped there, and the title has the
/// time that is left.
struct Running {
    menu: Submenu,
    stop: MenuItem,
    /// Below it.
    line: PredefinedMenuItem,
    /// Only while it runs.
    opening: RefCell<Option<Opening>>,
}

impl Running {
    fn new(menu: Submenu, stop: MenuItem) -> Self {
        Self {
            menu,
            stop,
            line: PredefinedMenuItem::separator(),
            opening: RefCell::default(),
        }
    }

    fn show(&self, runs: bool, title: impl Fn() -> String + 'static) {
        self.menu.set_text(title());
        let has_stop = self.opening.borrow().is_some();
        // Without the entry, choosing a time again, turning the tool off or quitting stops it, too.
        let _ = match (runs, has_stop) {
            (true, false) => self.menu.insert_items(&[&self.stop, &self.line], 0),
            (false, true) => self
                .menu
                .remove(&self.stop)
                .and_then(|()| self.menu.remove(&self.line)),
            _ => Ok(()),
        };
        let menu = self.menu.clone();
        self.opening
            .replace(runs.then(|| Opening::new(move || menu.set_text(title()))));
    }
}

impl Tray {
    /// `run` is called on the main thread.
    pub fn new(
        run: fn(Command),
        pressed: fn(Place) -> bool,
        set_menu: fn(bool),
    ) -> Result<Self, String> {
        follow_clicks(pressed, set_menu);
        let item = |title: &str| MenuItem::new(title, true, None);
        let capture = item("Capture");
        let delays =
            [3, 5, 10].map(|seconds| (item(&format!("Capture After {seconds} Seconds")), seconds));
        let open = item("Open Image…");
        let clipboard = item("Edit Clipboard Image");
        let trim = MenuItem::new("Edit Last Recording…", false, None);
        let last_saved = MenuItem::new("Show Last Saved File", false, None);
        let close_pins = MenuItem::new("Close Pinned Pictures", false, None);
        let record = item("Record");
        let pick_color = item("Pick a Color");
        let copy_text = item("Copy Text from Screen");
        let change_text = item("Change Copied Text");
        let ports = item("Open Ports");
        let rename = item("Rename Files…");
        let password = item("Make a Password");
        let convert = item("Convert Pictures…");
        let search = item("Quick Search");
        let snippets = item("Text Snippets");
        let monitor = item("System Monitor");
        let draw = item(DRAW);
        let measure = item("Measure the Screen");
        let history = item("Clipboard History");
        let recent = item("Recent Captures");
        let clear_history = item("Clear Clipboard History");
        let last_colors = Submenu::new("Last Colors", false);
        let colors: [_; Picked::IN_MENU] =
            std::array::from_fn(|_| IconMenuItem::new("", true, None, None));
        let contrast = item("");
        let [stop_awake, stop_timer] = [item("Stop"), item("Stop")];
        let spans = Span::USUAL.map(|span| (item(&span.to_string()), span));
        let awake_until = item("");
        let lengths = [
            (item("1 Hour"), Length::Hour),
            (item("2 Hours"), Length::TwoHours),
            (item("Until I Stop It"), Length::UntilStopped),
        ];
        let home = item("Open boomrust");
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
            (change_text.id().clone(), Command::ChangeText),
            (ports.id().clone(), Command::Ports),
            (rename.id().clone(), Command::Rename),
            (password.id().clone(), Command::Password),
            (convert.id().clone(), Command::Convert),
            (search.id().clone(), Command::Search),
            (snippets.id().clone(), Command::Snippets),
            (monitor.id().clone(), Command::Monitor),
            (draw.id().clone(), Command::Draw),
            (measure.id().clone(), Command::Measure),
            (history.id().clone(), Command::History),
            (trim.id().clone(), Command::Trim),
            (recent.id().clone(), Command::Recent),
            (clear_history.id().clone(), Command::ClearHistory),
            (contrast.id().clone(), Command::CopyContrast),
            (awake_until.id().clone(), Command::AwakeUntil),
            (stop_awake.id().clone(), Command::Awake(Wish::Stop)),
            (stop_timer.id().clone(), Command::Timer(timer::Wish::Stop)),
            (open.id().clone(), Command::OpenImage),
            (clipboard.id().clone(), Command::EditClipboard),
            (last_saved.id().clone(), Command::ShowLastSaved),
            (close_pins.id().clone(), Command::ClosePins),
            (home.id().clone(), Command::Home),
            (tools.id().clone(), Command::Tools),
            (settings.id().clone(), Command::Settings),
            (update.id().clone(), Command::Update),
            (quit.id().clone(), Command::Quit),
        ];
        commands.extend(
            (0..)
                .zip(&colors)
                .map(|(at, item)| (item.id().clone(), Command::CopyColor(at))),
        );
        commands.extend(
            delays
                .iter()
                .map(|(item, seconds)| (item.id().clone(), Command::CaptureIn(*seconds))),
        );

        commands.extend(
            spans
                .iter()
                .map(|(item, span)| (item.id().clone(), Command::Timer(timer::Wish::Start(*span)))),
        );
        commands.extend(
            lengths
                .iter()
                .map(|(item, length)| (item.id().clone(), Command::Awake(Wish::Start(*length)))),
        );
        commands.extend(
            switches
                .iter()
                .zip(SWITCHES)
                .map(|(item, (switch, _))| (item.id().clone(), Command::Switch(switch))),
        );

        let build = || -> tray_icon::menu::Result<[Submenu; 3]> {
            let more = Submenu::new("Screenshots", true);
            for (item, _) in &delays {
                more.append(item)?;
            }
            more.append(&PredefinedMenuItem::separator())?;
            more.append_items(&[&open, &clipboard, &close_pins])?;
            more.append(&PredefinedMenuItem::separator())?;
            for item in &switches {
                more.append(item)?;
            }
            let awake = awake::title(None, SystemTime::now());
            let awake = Submenu::with_items(
                awake,
                true,
                &[&lengths[0].0, &lengths[1].0, &awake_until, &lengths[2].0],
            )?;
            let timer = Submenu::new(timer::title(None, SystemTime::now()), true);
            for (item, _) in &spans {
                timer.append(item)?;
            }
            Ok([more, awake, timer])
        };
        let [more, keep_awake, timer] = build().map_err(|_| refused())?;
        let menu = Menu::new();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if let Some((_, command)) = commands.iter().find(|(id, _)| *id == event.id) {
                run(*command);
            }
        })));

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_icon_templated(icon(false))
            .with_tooltip("boomrust")
            .build()
            .map_err(|_| refused())?;
        Ok(Self {
            icon,
            capture,
            delays: delays.map(|(item, _)| item),
            record,
            pick_color,
            copy_text,
            change_text,
            ports,
            rename,
            password,
            convert,
            search,
            snippets,
            monitor,
            draw,
            measure,
            history,
            recent,
            clear_history,
            last_colors,
            colors,
            contrast,
            keep_awake: Running::new(keep_awake, stop_awake),
            awake_until,
            timer: Running::new(timer, stop_timer),
            trim,
            last_saved,
            close_pins,
            more,
            switches,
            home,
            tools,
            settings,
            quit,
            menu,
            update,
            has_update: Cell::new(false),
        })
    }

    /// Whether a click with the mouse opens the menu.
    pub fn open_menu_on_click(&self, opens: bool) {
        self.icon.set_show_menu_on_left_click(opens);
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
        for delay in &self.delays {
            delay.set_enabled(!is_recording);
        }
    }

    /// The line that starts drawing also ends it.
    pub fn show_drawing(&self, is_on: bool) {
        self.draw.set_text(if is_on { STOP_DRAWING } else { DRAW });
    }

    /// While a page is captured, the line for captures finishes that.
    pub fn show_scrolling(&self, scrolls: bool) {
        self.icon.set_title(Some(if scrolls { "●" } else { "" }));
        self.capture.set_text(if scrolls {
            "Finish Scrolling"
        } else {
            "Capture"
        });
        self.record.set_enabled(!scrolls);
        for delay in &self.delays {
            delay.set_enabled(!scrolls);
        }
    }

    /// Shows how long the timer still runs, or that there is none.
    pub fn show_timer(&self, timer: Option<Timer>) {
        self.timer.show(timer.is_some(), move || {
            timer::title(timer, SystemTime::now())
        });
    }

    /// Shows that the computer is kept awake, and in the menu for how long, or that it is not.
    pub fn show_awake(&self, awake: Option<Awake>) {
        self.keep_awake.show(awake.is_some(), move || {
            awake::title(awake, SystemTime::now())
        });
        let _ = self.icon.set_icon_templated(Some(icon(awake.is_some())));
        let tip = match awake {
            Some(_) => "boomrust keeps this Mac awake",
            None => "boomrust",
        };
        let _ = self.icon.set_tooltip(Some(tip));
    }

    /// The colors that were picked last.
    pub fn show_colors(&self, lines: Lines) {
        while self.last_colors.remove_at(0).is_some() {}
        self.last_colors.set_enabled(!lines.colors.is_empty());
        for (item, (title, color)) in self.colors.iter().zip(lines.colors) {
            // Twice as many pixels as it is high in the menu, for sharp displays.
            let side = 32;
            item.set_text(title);
            item.set_icon(Square::from_rgba(swatch(color, side), side, side).ok());
            // Without the line, the color can still be picked again.
            let _ = self.last_colors.append(item);
        }
        if let Some(title) = lines.contrast {
            self.contrast.set_text(title);
            let line = PredefinedMenuItem::separator();
            let _ = self.last_colors.append_items(&[&line, &self.contrast]);
        }
    }

    /// Fills the menu with what the tools that are on can do.
    pub fn show_tools(&self, tools: Tools) {
        while self.menu.remove_at(0).is_some() {}
        let line = PredefinedMenuItem::separator;
        let (after_tools, after_more) = (line(), line());
        let last = line();
        let mut items: Vec<&dyn IsMenuItem> = Vec::new();
        if self.has_update.get() {
            items.push(&self.update);
        }
        let after_home = line();
        items.extend([&self.home as &dyn IsMenuItem, &after_home]);
        // One line for each tool, in the same order as in Settings.
        for (is_on, item) in [
            (tools.change_text, &self.change_text as &dyn IsMenuItem),
            (tools.clipboard_history, &self.history),
            (tools.color_picker, &self.pick_color),
            (tools.convert_pictures, &self.convert),
            (tools.copy_text, &self.copy_text),
            (tools.draw_on_screen, &self.draw),
            (tools.keep_awake, &self.keep_awake.menu),
            (tools.password_maker, &self.password),
            (tools.port_finder, &self.ports),
            (tools.quick_search, &self.search),
            (tools.rename_files, &self.rename),
            (tools.text_snippets, &self.snippets),
            (tools.system_monitor, &self.monitor),
            (tools.timer, &self.timer.menu),
            (tools.recording, &self.record),
            (tools.screen_ruler, &self.measure),
            (tools.screenshots, &self.capture),
            (tools.have_lines(), &after_tools),
            // What else they can do.
            (tools.clipboard_history, &self.clear_history),
            (tools.color_picker, &self.last_colors),
            (tools.recording, &self.trim),
            (tools.recent_captures, &self.recent),
            (tools.screenshots, &self.more),
            (tools.saves(), &self.last_saved),
            (
                tools.saves() || tools.clipboard_history || tools.color_picker,
                &after_more,
            ),
        ] {
            if is_on {
                items.push(item);
            }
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
        self.awake_until
            .set_text(format!("Until {}", settings.awake_until));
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

    /// Whether there is a recording that can be trimmed.
    pub fn enable_trim(&self, on: bool) {
        self.trim.set_enabled(on);
    }

    pub fn enable_last_saved(&self) {
        self.last_saved.set_enabled(true);
    }
}

fn refused() -> String {
    "macOS did not accept the menu bar icon.".into()
}

/// Runs something each time a menu of boomrust opens, however that happens.
struct Opening(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Opening {
    fn new(run: impl Fn() + 'static) -> Self {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| run());
        // SAFETY: AppKit sends this on the main thread, where the menu was made, and without a queue the
        // block runs there at once.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSMenuDidBeginTrackingNotification),
                None,
                None,
                &block,
            )
        };
        Self(observer)
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        // SAFETY: it is what the center gave for the block.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(self.0.as_ref()) };
    }
}

/// Where the icon is, in pixels from the top left corner of the main display.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Asks with each click whether it opens the menu. Without the mouse, such as with VoiceOver, the icon always
/// does, because `tray-icon` tells nothing about that. So the menu is off only while the button is down.
fn follow_clicks(pressed: fn(Place) -> bool, set_menu: fn(bool)) {
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state,
            rect,
            ..
        } = event
        else {
            return;
        };
        if button_state == MouseButtonState::Up {
            return set_menu(true);
        }
        // That is a right click on a Mac.
        if NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Control) {
            return;
        }
        set_menu(pressed(Place {
            left: rect.position.x,
            top: rect.position.y,
            width: f64::from(rect.size.width),
            height: f64::from(rect.size.height),
        }));
    }));
}

/// boomrust's mark, the same as in the app icon. It has a dot while the computer is kept awake.
/// macOS uses only the opacity and picks the color.
fn icon(has_dot: bool) -> Icon {
    const SIZE: u32 = 36;
    let draw = if has_dot {
        mark::draw_with_dot
    } else {
        mark::draw
    };
    let rgba = draw(SIZE)
        .into_iter()
        .flat_map(|alpha| [0, 0, 0, alpha])
        .collect();
    Icon::from_rgba(rgba, SIZE, SIZE).expect("the icon has the size it says")
}
