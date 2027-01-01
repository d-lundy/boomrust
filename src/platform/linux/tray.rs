//! The icon in the panel and its menu.
//!
//! The desktop draws both. boomrust only describes them on D-Bus, with the two interfaces that KDE,
//! Ubuntu, and most panels know. Plain GNOME has no place for such icons.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use zbus::{MatchRule, ObjectPath, OwnedVariant, Variant, fdo, interface, message::Type};

use super::{
    bus::{self, APP_ID},
    events::on_main_thread,
};
use crate::core::{
    awake::{self, Awake, Clock, Length, Wish},
    color::{Lines, swatch},
    document::Color,
    files::encode_png,
    mark,
    picture::Picture,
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
    /// Compares a file with its SHA-256.
    Check,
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

/// What people change often enough to have it here too.
const SWITCHES: [(Switch, &str); 5] = [
    (Switch::HighlightWindows, "Highlight Windows"),
    (Switch::Magnifier, "Show Magnifier"),
    (Switch::Pointer, "Include Mouse Pointer"),
    (Switch::Confirmations, "Confirm Copies and Saves"),
    (Switch::Sounds, "Play Sound"),
];

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
/// The widest text next to the icon.
const LABEL_GUIDE: &str = "0:00:00";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

#[derive(Clone, Default)]
struct State {
    has_last_saved: bool,
    can_trim: bool,
    has_pins: bool,
    switches: [bool; 5],
    /// The line about a newer version, and whether it can be chosen.
    update: Option<(String, bool)>,
    /// For how many seconds a recording has been running.
    recorded: Option<u64>,
    /// Whether a page is being captured while the user scrolls.
    scrolls: bool,
    /// Whether the user draws on the screen.
    draws: bool,
    /// While the computer is kept awake.
    awake: Option<Awake>,
    /// While a timer runs.
    timer: Option<Timer>,
    /// The time of day that the menu offers.
    awake_until: Clock,
    colors: Lines,
    tools: Tools,
    /// Counts the changes, so that the panel knows whether its copy is old.
    revision: u32,
}

type Shared = Arc<Mutex<State>>;

fn read(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One line of the menu.
struct Entry {
    title: Cow<'static, str>,
    /// `None` for a line between others and for a menu inside the menu.
    command: Option<Command>,
    is_usable: bool,
    is_checked: Option<bool>,
    /// An entry that is not shown keeps its number, so that a click on an old copy of the menu does
    /// nothing wrong.
    is_shown: bool,
    /// Shown as a small square in front of the title.
    color: Option<Color>,
    inside: Vec<Self>,
}

impl Entry {
    fn new(title: impl Into<Cow<'static, str>>, command: Command) -> Self {
        Self {
            title: title.into(),
            command: Some(command),
            is_usable: true,
            is_checked: None,
            is_shown: true,
            color: None,
            inside: Vec::new(),
        }
    }

    fn menu(title: impl Into<Cow<'static, str>>, inside: Vec<Self>) -> Self {
        Self {
            command: None,
            inside,
            ..Self::new(title, Command::Quit)
        }
    }

    fn usable(self, is_usable: bool) -> Self {
        Self { is_usable, ..self }
    }

    fn shown(self, is_shown: bool) -> Self {
        Self { is_shown, ..self }
    }

    fn look(&self) -> HashMap<String, OwnedVariant> {
        let mut look: HashMap<String, Variant> = HashMap::new();
        if self.title.is_empty() {
            look.insert("type".into(), "separator".into());
        } else {
            // One underscore marks the letter to press, two are a real one.
            look.insert("label".into(), self.title.to_string().into());
            look.insert("enabled".into(), self.is_usable.into());
        }
        if let Some(is_checked) = self.is_checked {
            look.insert("toggle-type".into(), "checkmark".into());
            look.insert("toggle-state".into(), i32::from(is_checked).into());
        }
        if !self.inside.is_empty() {
            look.insert("children-display".into(), "submenu".into());
        }
        let side = 16;
        let picture = |color| Picture::new(side, side, swatch(color, side)).ok();
        if let Some(png) = self
            .color
            .and_then(picture)
            .and_then(|it| encode_png(&it).ok())
        {
            look.insert("icon-data".into(), png.into());
        }
        let look = look.into_iter();
        look.filter_map(|(name, value)| Some((name, value.try_into().ok()?)))
            .collect()
    }
}

fn entries(state: &State) -> Vec<Entry> {
    let line = || Entry::menu("", Vec::new());
    let is_free = state.recorded.is_none() && !state.scrolls;
    let later = [
        (3, "Capture After _3 Seconds"),
        (5, "Capture After _5 Seconds"),
        (10, "Capture After _10 Seconds"),
    ];
    let later = later
        .map(|(seconds, title)| Entry::new(title, Command::CaptureIn(seconds)).usable(is_free));
    let options = SWITCHES.into_iter().zip(state.switches);
    let options = options.map(|((switch, title), is_on)| Entry {
        is_checked: Some(is_on),
        ..Entry::new(title, Command::Switch(switch))
    });
    let record = match state.recorded {
        Some(_) => "Stop _Recording",
        None => "_Record",
    };
    let capture = if state.scrolls {
        "_Finish Scrolling"
    } else {
        "_Capture"
    };
    let draw = if state.draws {
        "Stop _Drawing"
    } else {
        "_Draw on Screen"
    };
    let lengths = [
        (Length::Hour, "_1 Hour"),
        (Length::TwoHours, "_2 Hours"),
        (Length::UntilStopped, "_Until I Stop It"),
    ];
    let [hour, hours, endless] =
        lengths.map(|(length, title)| Entry::new(title, Command::Awake(Wish::Start(length))));
    let until = Entry::new(format!("Un_til {}", state.awake_until), Command::AwakeUntil);
    let is_awake = state.awake.is_some();
    let mut awake = vec![
        Entry::new("_Stop", Command::Awake(Wish::Stop)).shown(is_awake),
        line().shown(is_awake),
    ];
    awake.extend([hour, hours, until, endless]);
    let awake_title = awake::title(state.awake, SystemTime::now()).replacen("wake", "_wake", 1);
    let mut timer = vec![
        Entry::new("_Stop", Command::Timer(timer::Wish::Stop)).shown(state.timer.is_some()),
        line().shown(state.timer.is_some()),
    ];
    timer.extend(
        Span::USUAL
            .map(|span| Entry::new(span.to_string(), Command::Timer(timer::Wish::Start(span)))),
    );
    let timer_title = timer::title(state.timer, SystemTime::now()).replacen("er", "_er", 1);
    let Tools {
        screenshots,
        recent_captures,
        list_captures: _,
        recording,
        color_picker,
        copy_text,
        clipboard_history,
        change_text,
        port_finder,
        convert_pictures,
        screen_ruler,
        quick_search,
        text_snippets,
        system_monitor,
        draw_on_screen,
        // It has no line, because the menu itself is in front then.
        snap_windows: _,
        file_check,
        rename_files,
        password_maker,
        timer: has_timer,
        keep_awake,
    } = state.tools;
    let numbered = (0..).zip(&state.colors.colors);
    let mut colors: Vec<_> = numbered
        .map(|(at, (title, color))| Entry {
            color: Some(*color),
            ..Entry::new(title.clone(), Command::CopyColor(at))
        })
        .collect();
    let has_colors = !colors.is_empty();
    if let Some(contrast) = &state.colors.contrast {
        colors.push(line());
        colors.push(Entry::new(contrast.clone(), Command::CopyContrast));
    }
    let saves = state.tools.saves();
    let any = state.tools.have_lines();
    let last = Entry::new("Show _Last Saved File", Command::ShowLastSaved);
    let pins = Entry::new("Close _Pinned Pictures", Command::ClosePins);
    let (update, is_update_usable) = state.update.clone().unwrap_or_default();
    let mut more: Vec<Entry> = later.into();
    more.extend([
        line(),
        Entry::new("_Open Image…", Command::OpenImage),
        Entry::new("_Edit Clipboard Image", Command::EditClipboard),
        pins.usable(state.has_pins),
        line(),
    ]);
    more.extend(options);
    vec![
        Entry::new("Open _boomrust", Command::Home),
        line(),
        // One line for each tool, in the same order as in Settings.
        Entry::new("Chan_ge Copied Text", Command::ChangeText).shown(change_text),
        Entry::new("Clipboard _History", Command::History).shown(clipboard_history),
        Entry::new("Pic_k a Color", Command::PickColor).shown(color_picker),
        Entry::new("Con_vert Pictures…", Command::Convert).shown(convert_pictures),
        Entry::new("Copy Te_xt from Screen", Command::CopyText).shown(copy_text),
        Entry::new(draw, Command::Draw).shown(draw_on_screen),
        Entry::new("Check _a File…", Command::Check).shown(file_check),
        Entry::menu(awake_title, awake).shown(keep_awake),
        Entry::new("Make a Passw_ord", Command::Password).shown(password_maker),
        Entry::new("Open _Ports", Command::Ports).shown(port_finder),
        Entry::new("Q_uick Search", Command::Search).shown(quick_search),
        Entry::new("Rename _Files…", Command::Rename).shown(rename_files),
        Entry::new("Text S_nippets", Command::Snippets).shown(text_snippets),
        Entry::new("System Mon_itor", Command::Monitor).shown(system_monitor),
        Entry::menu(timer_title, timer).shown(has_timer),
        Entry::new(record, Command::Record)
            .usable(!state.scrolls)
            .shown(recording),
        Entry::new("_Measure the Screen", Command::Measure).shown(screen_ruler),
        Entry::new(capture, Command::Capture)
            .usable(is_free || state.scrolls)
            .shown(screenshots),
        line().shown(any),
        // What else they can do.
        Entry::new("Clear Clipboard Histor_y", Command::ClearHistory).shown(clipboard_history),
        Entry::menu("Last C_olors", colors)
            .usable(has_colors)
            .shown(color_picker),
        Entry::new("E_dit Last Recording…", Command::Trim)
            .usable(state.can_trim)
            .shown(recording),
        Entry::new("Rece_nt Captures", Command::Recent).shown(recent_captures),
        Entry::menu("Scr_eenshots", more).shown(screenshots),
        last.usable(state.has_last_saved).shown(saves),
        line().shown(saves || clipboard_history || color_picker),
        Entry::new("_Tools…", Command::Tools),
        Entry::new("_Settings…", Command::Settings),
        Entry::new(update, Command::Update)
            .usable(is_update_usable)
            .shown(state.update.is_some()),
        line(),
        Entry::new("_Quit boomrust", Command::Quit),
    ]
}

/// All entries with their numbers. The menu itself is number 0, and an entry inside another one
/// has a hundred times that number in front.
fn find(entries: Vec<Entry>, number: i32) -> Option<Entry> {
    let (outer, inner) = if number >= 100 {
        (number / 100, Some(number % 100))
    } else {
        (number, None)
    };
    let at = usize::try_from(outer).ok()?.checked_sub(1)?;
    let entry = entries.into_iter().nth(at)?;
    if !entry.is_shown {
        return None;
    }
    let Some(inner) = inner else {
        return Some(entry);
    };
    let at = usize::try_from(inner).ok()?.checked_sub(1)?;
    let entry = entry.inside.into_iter().nth(at)?;
    entry.is_shown.then_some(entry)
}

/// A line with its number, its look and the lines inside it.
type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

fn layout(number: i32, entry: &Entry, depth: i32) -> Layout {
    let mut inside = Vec::new();
    if depth != 0 {
        let numbered = (1..).zip(&entry.inside);
        for (at, entry) in numbered.filter(|(_, entry)| entry.is_shown) {
            let line = layout(number * 100 + at, entry, depth - 1);
            inside.extend(OwnedVariant::try_from(Variant::from(line)));
        }
    }
    (number, entry.look(), inside)
}

struct Item {
    state: Shared,
}

impl Item {
    fn recorded(&self) -> Option<u64> {
        read(&self.state).recorded
    }

    fn is_awake(&self) -> bool {
        read(&self.state).awake.is_some()
    }
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    // There is no `Activate`, because then some panels wait for a second click before they open
    // the menu.

    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        APP_ID
    }

    #[zbus(property)]
    fn title(&self) -> String {
        match self.recorded() {
            Some(seconds) => format!("boomrust is recording, {}", time_text(seconds)),
            None if self.is_awake() => "boomrust keeps the computer awake".into(),
            None => "boomrust".into(),
        }
    }

    /// Ubuntu shows this next to the icon.
    #[zbus(property, name = "XAyatanaLabel")]
    fn label(&self) -> String {
        self.recorded().map_or_else(String::new, time_text)
    }

    #[zbus(property, name = "XAyatanaLabelGuide")]
    fn label_guide(&self) -> &str {
        LABEL_GUIDE
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    /// Panels give this one the right color. It is there once boomrust is installed.
    #[zbus(property)]
    fn icon_name(&self) -> String {
        match self.recorded() {
            Some(_) => String::new(),
            None if self.is_awake() => format!("{APP_ID}-awake-symbolic"),
            None => format!("{APP_ID}-symbolic"),
        }
    }

    /// For when it is not installed. During a recording, it is red.
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        let [red, green, blue] = match self.recorded() {
            Some(_) => [232, 60, 60],
            None => [255; 3],
        };
        let draw = match self.is_awake() {
            true => mark::draw_with_dot,
            false => mark::draw,
        };
        let sizes = [22u32, 32, 48].into_iter();
        let pictures = sizes.map(|side| {
            let opacity = draw(side).into_iter();
            let argb = opacity.flat_map(|opacity| [opacity, red, green, blue]);
            (side as i32, side as i32, argb.collect())
        });
        pictures.collect()
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(MENU_PATH)
    }
}

struct Menu {
    state: Shared,
    run: fn(Command),
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        parent: i32,
        depth: i32,
        _names: Vec<String>,
    ) -> fdo::Result<(u32, Layout)> {
        let state = read(&self.state).clone();
        let lines = entries(&state);
        let entry = if parent == 0 {
            Some(Entry::menu("boomrust", lines))
        } else {
            find(lines, parent)
        };
        let entry = entry.ok_or_else(|| fdo::Error::InvalidArgs("unknown entry".into()))?;
        Ok((state.revision, layout(parent, &entry, depth)))
    }

    fn get_group_properties(
        &self,
        numbers: Vec<i32>,
        _names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedVariant>)> {
        let state = read(&self.state).clone();
        let known = numbers.into_iter();
        known
            .filter_map(|number| Some((number, find(entries(&state), number)?.look())))
            .collect()
    }

    fn get_property(&self, number: i32, name: &str) -> fdo::Result<OwnedVariant> {
        let entry = find(entries(&read(&self.state)), number);
        let value = entry.and_then(|entry| entry.look().remove(name));
        value.ok_or_else(|| fdo::Error::InvalidArgs("unknown entry".into()))
    }

    fn event(&self, number: i32, kind: &str, _data: OwnedVariant, _time: u32) {
        if kind != "clicked" {
            return;
        }
        let entry = find(entries(&read(&self.state)), number);
        if let Some(command) = entry.and_then(|entry| entry.command) {
            let run = self.run;
            on_main_thread(move || run(command));
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        for (number, kind, data, time) in events {
            self.event(number, &kind, data, time);
        }
        Vec::new()
    }

    /// Every change is announced, so the panel's copy is never old. Only the time that is left is not,
    /// because nothing here runs like a clock.
    fn about_to_show(&self, number: i32) -> bool {
        let mut state = read(&self.state);
        let runs =
            state.timer.is_some() || state.awake.is_some_and(|awake| awake.until().is_some());
        let is_old = number == 0 && runs;
        if is_old {
            state.revision += 1;
        }
        is_old
    }

    fn about_to_show_group(&self, numbers: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        let is_old = numbers.contains(&0) && self.about_to_show(0);
        (if is_old { vec![0] } else { Vec::new() }, Vec::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

pub struct Tray {
    state: Shared,
}

fn register() -> zbus::Result<()> {
    let connection = bus::session()?;
    let name = connection.unique_name().map(|name| name.to_string());
    let name = name.unwrap_or_default();
    let method = "RegisterStatusNotifierItem";
    bus::call(WATCHER, "/StatusNotifierWatcher", WATCHER, method, &name)?;
    Ok(())
}

impl Tray {
    /// `run` is called on the main thread. Without a panel for icons this works too, and the icon
    /// appears as soon as there is one.
    pub fn new(run: fn(Command)) -> Self {
        let state = Shared::default();
        let tray = Self {
            state: state.clone(),
        };
        // Desktops start their panels at the same time as boomrust, so nothing may wait for them.
        std::thread::spawn(move || {
            if let Err(error) = offer(state, run) {
                eprintln!("The panel gets no icon: {error}");
            }
        });
        tray
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = read(&self.state);
        change(&mut state);
        state.revision += 1;
        let revision = state.revision;
        drop(state);
        std::thread::spawn(move || {
            emit(
                MENU_PATH,
                "com.canonical.dbusmenu",
                "LayoutUpdated",
                &(revision, 0),
            );
        });
    }

    /// Shows how long a recording has been running, or that there is none.
    pub fn show_recording(&self, seconds: Option<u64>) {
        let before = read(&self.state).recorded;
        if before.is_some() == seconds.is_some() {
            read(&self.state).recorded = seconds;
        } else {
            self.change(|state| state.recorded = seconds);
        }
        std::thread::spawn(move || {
            const ITEM: &str = "org.kde.StatusNotifierItem";
            if before.is_some() != seconds.is_some() {
                emit(ITEM_PATH, ITEM, "NewIcon", &());
            }
            emit(ITEM_PATH, ITEM, "NewTitle", &());
            let label = seconds.map_or_else(String::new, time_text);
            emit(ITEM_PATH, ITEM, "XAyatanaNewLabel", &(label, LABEL_GUIDE));
        });
    }

    /// The line that starts drawing also ends it.
    pub fn show_drawing(&self, is_on: bool) {
        self.change(|state| state.draws = is_on);
    }

    /// While a page is captured, the line for captures finishes that.
    pub fn show_scrolling(&self, scrolls: bool) {
        self.change(|state| state.scrolls = scrolls);
    }

    /// Shows how long the timer still runs, or that there is none.
    pub fn show_timer(&self, timer: Option<Timer>) {
        self.change(|state| state.timer = timer);
    }

    /// Shows that the computer is kept awake, and in the menu for how long, or that it is not.
    pub fn show_awake(&self, awake: Option<Awake>) {
        self.change(|state| state.awake = awake);
        std::thread::spawn(|| {
            const ITEM: &str = "org.kde.StatusNotifierItem";
            emit(ITEM_PATH, ITEM, "NewIcon", &());
            emit(ITEM_PATH, ITEM, "NewTitle", &());
        });
    }

    /// Checks what is on.
    pub fn show_switches(&self, settings: &Settings) {
        let switches = SWITCHES.map(|(switch, _)| settings.is_on(switch));
        let until = settings.awake_until;
        let is_new = {
            let state = read(&self.state);
            state.switches != switches || state.awake_until != until
        };
        if is_new {
            self.change(|state| {
                state.switches = switches;
                state.awake_until = until;
            });
        }
    }

    /// The colors that were picked last.
    pub fn show_colors(&self, colors: Lines) {
        if read(&self.state).colors != colors {
            self.change(|state| state.colors = colors);
        }
    }

    /// The menu has only what the tools that are on can do.
    pub fn show_tools(&self, tools: Tools) {
        if read(&self.state).tools != tools {
            self.change(|state| state.tools = tools);
        }
    }

    /// Tells about a newer version.
    pub fn show_update(&self, stage: &Stage) {
        let update = stage.menu_line();
        if read(&self.state).update != update {
            self.change(|state| state.update = update);
        }
    }

    pub fn enable_close_pins(&self, on: bool) {
        if read(&self.state).has_pins != on {
            self.change(|state| state.has_pins = on);
        }
    }

    /// Whether there is a recording that can be trimmed.
    pub fn enable_trim(&self, on: bool) {
        if read(&self.state).can_trim != on {
            self.change(|state| state.can_trim = on);
        }
    }

    pub fn enable_last_saved(&self) {
        if !read(&self.state).has_last_saved {
            self.change(|state| state.has_last_saved = true);
        }
    }
}

/// Tells every panel that something has changed.
fn emit(
    path: &str,
    interface: &str,
    name: &str,
    body: &(impl serde::Serialize + zbus::DynamicType),
) {
    if let Ok(connection) = bus::session() {
        let sent = connection.emit_signal(None::<&str>, path, interface, name, body);
        let _ = zbus::block_on(sent);
    }
}

fn offer(state: Shared, run: fn(Command)) -> zbus::Result<()> {
    let connection = bus::session()?;
    let server = connection.object_server();
    zbus::block_on(async {
        let item = Item {
            state: state.clone(),
        };
        server.at(ITEM_PATH, item).await?;
        server.at(MENU_PATH, Menu { state, run }).await
    })?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, WATCHER)
        .build()?;
    // The panel can start later, or start again.
    bus::listen(rule, |message| {
        let owner = message.body().deserialize::<(String, String, String)>();
        if owner.is_ok_and(|(_, _, new)| !new.is_empty()) {
            let _ = register();
        }
    })?
    .until_the_end();
    // It is no problem if there is none yet.
    let _ = register();
    Ok(())
}

/// Whether there is a panel that shows such icons.
pub fn has_panel() -> bool {
    let answer = bus::call(
        WATCHER,
        "/StatusNotifierWatcher",
        "org.freedesktop.DBus.Properties",
        "Get",
        &(WATCHER, "IsStatusNotifierHostRegistered"),
    );
    let has_one = answer.and_then(|answer| answer.body().deserialize::<OwnedVariant>());
    has_one.is_ok_and(|has_one| bool::try_from(has_one).unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::system::local_time;

    const ALL: Tools = Tools {
        screenshots: true,
        recent_captures: true,
        recording: true,
        color_picker: true,
        copy_text: true,
        clipboard_history: true,
        change_text: true,
        port_finder: true,
        convert_pictures: true,
        screen_ruler: true,
        quick_search: true,
        text_snippets: true,
        system_monitor: true,
        draw_on_screen: true,
        snap_windows: true,
        file_check: true,
        rename_files: true,
        password_maker: true,
        timer: true,
        keep_awake: true,
        list_captures: true,
    };

    #[test]
    fn only_tools_that_are_on_are_in_the_menu() {
        let shown = |[
            screenshots,
            recording,
            color_picker,
            copy_text,
            clipboard_history,
            keep_awake,
            change_text,
            port_finder,
            convert_pictures,
            screen_ruler,
            quick_search,
            text_snippets,
            system_monitor,
            file_check,
            timer,
            draw_on_screen,
            rename_files,
            password_maker,
        ]: [bool; 18]|
         -> Vec<String> {
            let state = State {
                tools: Tools {
                    list_captures: true,
                    screenshots,
                    recent_captures: screenshots,
                    recording,
                    color_picker,
                    copy_text,
                    clipboard_history,
                    keep_awake,
                    change_text,
                    port_finder,
                    convert_pictures,
                    screen_ruler,
                    quick_search,
                    text_snippets,
                    system_monitor,
                    draw_on_screen,
                    snap_windows: false,
                    file_check,
                    rename_files,
                    password_maker,
                    timer,
                },
                ..State::default()
            };
            let all = Entry::menu("boomrust", entries(&state));
            let (_, _, lines) = layout(0, &all, 1);
            // What is not shown can't be clicked either.
            let clickable = (1..100).filter_map(|number| find(entries(&state), number));
            assert_eq!(clickable.count(), lines.len());
            let shown = all.inside.into_iter().filter(|entry| entry.is_shown);
            shown.map(|entry| entry.title.replace('_', "")).collect()
        };
        assert_eq!(
            shown([false; 18]),
            [
                "Open boomrust",
                "",
                "Tools…",
                "Settings…",
                "",
                "Quit boomrust"
            ]
        );
        assert_eq!(
            shown([
                false, true, false, false, false, false, false, false, false, false, false, false,
                false, false, false, false, false, false
            ]),
            [
                "Open boomrust",
                "",
                "Record",
                "",
                "Edit Last Recording…",
                "Show Last Saved File",
                "",
                "Tools…",
                "Settings…",
                "",
                "Quit boomrust"
            ]
        );
        assert_eq!(
            shown([
                false, false, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true
            ]),
            [
                "Open boomrust",
                "",
                "Change Copied Text",
                "Clipboard History",
                "Pick a Color",
                "Convert Pictures…",
                "Copy Text from Screen",
                "Draw on Screen",
                "Check a File…",
                "Keep Awake",
                "Make a Password",
                "Open Ports",
                "Quick Search",
                "Rename Files…",
                "Text Snippets",
                "System Monitor",
                "Timer",
                "Measure the Screen",
                "",
                "Clear Clipboard History",
                "Last Colors",
                "",
                "Tools…",
                "Settings…",
                "",
                "Quit boomrust"
            ]
        );
        assert!(
            !shown([
                true, false, false, false, false, false, false, false, false, false, false, false,
                false, false, false, false, false, false
            ])
            .contains(&"Record".into())
        );
        assert_eq!(shown([true; 18]).len(), 32);
    }

    /// Fails if it is not in the menu.
    fn number_of(state: &State, title: &str) -> i32 {
        let at = entries(state)
            .iter()
            .position(|entry| entry.is_shown && entry.title == title);
        i32::try_from(at.unwrap()).unwrap() + 1
    }

    fn entry_of(state: &State, title: &str) -> Entry {
        find(entries(state), number_of(state, title)).unwrap()
    }

    #[test]
    fn every_line_is_found_by_its_number() {
        let state = State {
            has_pins: true,
            tools: ALL,
            ..State::default()
        };
        let title = |number| find(entries(&state), number).map(|entry| entry.title.into_owned());
        let (awake_at, more) = (
            number_of(&state, "Keep A_wake"),
            number_of(&state, "Scr_eenshots") * 100,
        );
        assert_eq!(title(4), Some("Clipboard _History".into()));
        assert_eq!(title(more + 3), Some("Capture After _10 Seconds".into()));
        assert_eq!(title(more + 13), Some("Play Sound".into()));
        let last = number_of(&state, "_Quit boomrust");
        for wrong in [
            0,
            -1,
            // An update, which there is not.
            last - 2,
            last + 1,
            awake_at * 100 + 1,
            awake_at * 100 + 2,
            awake_at * 100 + 7,
            number_of(&state, "_Capture") * 100 + 1,
            number_of(&state, "Last C_olors") * 100 + 1,
            more,
            more + 14,
            i32::MIN,
            i32::MAX,
        ] {
            assert_eq!(title(wrong), None, "{wrong}");
        }
        let recording = State {
            recorded: Some(3),
            ..state.clone()
        };
        number_of(&recording, "Stop _Recording");
        assert!(!entry_of(&recording, "_Capture").is_usable);
        let scrolling = State {
            scrolls: true,
            ..state.clone()
        };
        assert!(!entry_of(&scrolling, "_Record").is_usable);
        assert!(entry_of(&scrolling, "_Finish Scrolling").is_usable);
        let all = Entry::menu("boomrust", entries(&state));
        let (_, _, lines) = layout(0, &all, -1);
        assert_eq!(lines.len(), entries(&state).len() - 1);
        let (_, _, lines) = layout(0, &all, 0);
        assert!(lines.is_empty());
        let awake = State {
            awake: Some(Awake::new(
                Length::TwoHours,
                SystemTime::now(),
                local_time(),
            )),
            ..state.clone()
        };
        let entry = |number| find(entries(&awake), number).unwrap();
        assert_eq!(entry(awake_at).title, "A_wake: 2 h left");
        assert_eq!(
            entry(awake_at * 100 + 1).command,
            Some(Command::Awake(Wish::Stop))
        );
        let one = Command::Awake(Wish::Start(Length::Hour));
        assert_eq!(entry(awake_at * 100 + 3).command, Some(one));
        assert_eq!(entry(awake_at * 100 + 5).command, Some(Command::AwakeUntil));
        assert_eq!(entry(awake_at * 100 + 5).title, "Un_til 18:00");
        let menu = Menu {
            state: Arc::new(Mutex::new(awake)),
            run: |_| {},
        };
        assert!(menu.about_to_show(0) && !menu.about_to_show(2));
        assert_eq!(menu.about_to_show_group(vec![2, 0]).0, [0]);
        assert_eq!(read(&menu.state).revision, 2);
        let update = State {
            update: Some(("Download…".into(), true)),
            ..state.clone()
        };
        let command = |number| find(entries(&update), number).and_then(|entry| entry.command);
        assert_eq!(command(last - 2), Some(Command::Update));
        assert_eq!(command(last), Some(Command::Quit));
        for not_usable in ["Last C_olors", "Show _Last Saved File"] {
            let look = entry_of(&state, not_usable).look();
            assert_eq!(look.get("enabled"), Some(&OwnedVariant::from(false)));
        }
    }

    #[test]
    fn the_last_colors_are_a_menu_with_pictures() {
        let state = State {
            tools: ALL,
            colors: Lines {
                colors: vec![("#FF0000".into(), [255, 0, 0]), ("#000000".into(), [0; 3])],
                contrast: Some("Contrast".into()),
            },
            ..State::default()
        };
        let entry = |number| find(entries(&state), number);
        let colors = number_of(&state, "Last C_olors") * 100;
        let command = |number| entry(number).and_then(|entry| entry.command);
        assert_eq!(command(colors + 2), Some(Command::CopyColor(1)));
        assert_eq!(command(colors + 4), Some(Command::CopyContrast));
        assert_eq!(command(colors + 5), None);
        let look = entry(colors + 1).unwrap().look();
        let picture = Vec::<u8>::try_from(look["icon-data"].try_clone().unwrap()).unwrap();
        assert!(picture.starts_with(b"\x89PNG"));
        assert!(!entry(colors + 4).unwrap().look().contains_key("icon-data"));
    }
}
