//! The process that keeps running: it ties the icon, the shortcut and the capture screen together,
//! and starts the windows.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::Command as Process,
    time::Instant,
};

use super::{
    clipboard, desktop_keys, dialog, drawing,
    events::{self, main_thread},
    identity,
    link::{self, WindowLink},
    log,
    notice::Notice,
    pin::{self, Pin},
    recorder::{self, Order, Recorder, Sounds},
    requests,
    select::{self, News, Selecting},
    shortcuts::{self, HotKey, Keys},
    system, timing,
    tray::{Command, Tray},
    wayland,
};
use crate::core::snap::Place;
use crate::core::{
    card::{Card, Near, What},
    color::{Lines, Picked},
    command,
    document::Color,
    files::{self, Target},
    history::Source,
    message::{Act, FromWindow, ToWindow},
    picture::Picture,
    reading::Found,
    request::Request,
    selection::PointRect,
    settings::{Change, Settings, Switch, Tools},
    shortcut::{Keeper, Purpose, Shortcut, Then},
    update,
};
use crate::platform::{
    awake, history, library, reader, recent, running,
    scroll::{self, Scroller},
    snap, timer, updates,
};

enum Capture {
    Idle,
    /// Seconds left, and which countdown this is, so that a cancelled one does nothing.
    CountingDown(u32, Then, u32),
    Selecting(Selecting),
}

/// A recording that has not ended yet.
struct Running {
    number: u32,
    /// For the bar that shows how long it is.
    near: Near,
    recorder: Recorder,
    /// When the first frame was recorded.
    since: Option<Instant>,
    is_stopped: bool,
    then_quit: bool,
    problem: Option<String>,
}

/// What to record, while the user chooses what the video should have.
struct Asked {
    order: Order,
    near: Near,
    /// The bar goes away now, and would otherwise be in the video.
    is_starting: bool,
}

struct App {
    tray: Tray,
    /// Where the last thing was that was copied from the screen.
    near: Near,
    /// The colors in the menu.
    picked: Picked,
    capture: Capture,
    asked: Option<Asked>,
    recording: Option<Running>,
    scrolling: Option<Scrolling>,
    /// Counts recordings, so that late news about an old one is ignored.
    recordings: u32,
    shortcuts: Shortcuts,
    windows: Vec<(WindowLink, &'static str)>,
    /// An editor that has started but has no picture yet. Starting takes longer than the
    /// user needs to click Edit, so it begins as soon as something is selected.
    next_editor: Option<WindowLink>,
    notice: Option<Notice>,
    pins: Vec<Pin>,
    /// Counts notices, countdowns and captures, so that an old timer does not end a new one.
    timer: u32,
    last_saved: Option<PathBuf>,
    /// The last one of them that is a video.
    last_video: Option<PathBuf>,
    /// The problem with the settings file that the user already knows about.
    known_problem: Option<String>,
    /// Messages, as title and text, that wait until no capture is in the way.
    waiting: Vec<(String, String)>,
    /// The windows that were open when the main one went away for a moment. Later ones come first.
    resting_for: Option<Vec<u32>>,
    /// The tools that boomrust is running for. `None` until it has started.
    tools: Option<Tools>,
    /// The first window opens once the desktop has its answer about the shortcuts.
    welcome_waits: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` with the app's state. Must not be nested, and `f` must not run a dialog,
/// because events keep arriving while a dialog is open.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with_borrow_mut(|app| app.as_mut().map(f))
}

/// `request` is what the user started boomrust for, if anything.
pub fn run(after_restart: bool, request: Option<Request>) {
    let mt = main_thread();
    let failed = |reason: &str| dialog::error(mt, "boomrust could not start", reason);
    let _only_copy = match system::become_only_copy(after_restart) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            // The running copy shows its window, as when it is started again.
            let _ = requests::pass_on(&request.unwrap_or(Request::Home));
            return;
        }
        Err(reason) => return failed(&reason),
    };

    // Before anything talks to the desktop.
    if system::has_wayland() {
        identity::settle();
    }
    let file = system::settings_file();
    let first_run = !file.exists();
    let loaded = file.load();
    let tray = Tray::new(run_command);
    let last_saved = system::read_path(&system::last_saved_file());
    let last_video = last_saved.clone().filter(|path| files::is_video(path));
    tray.enable_trim(last_video.is_some());
    if last_saved.is_some() {
        tray.enable_last_saved();
    }
    APP.set(Some(App {
        tray,
        near: Near::default(),
        picked: Picked::default(),
        capture: Capture::Idle,
        asked: None,
        recording: None,
        scrolling: None,
        recordings: 0,
        shortcuts: Shortcuts::new(),
        windows: Vec::new(),
        next_editor: None,
        notice: None,
        pins: Vec::new(),
        timer: 0,
        last_video,
        last_saved,
        known_problem: None,
        waiting: Vec::new(),
        resting_for: None,
        tools: None,
        welcome_waits: false,
    }));

    use_looks(&loaded.settings);
    awake::start(AWAKE, &loaded.settings);
    timer::start(TIMER);
    history::start(HISTORY);
    if system::has_wayland() {
        wayland::when_ended(events::quit);
    }

    // Dialogs need the event loop, so they wait for it to start.
    run_soon(move || {
        let refused = use_tools(&loaded.settings);
        history::follow(&loaded.settings);
        report_problem(loaded.problem);
        // The command line is a convenience, so boomrust works without it too.
        if let Err(reason) = requests::listen(|request| run_soon(move || answer(request))) {
            eprintln!("The command line will not reach boomrust: {reason}");
        }
        if first_run && asks_first() {
            // The desktop shows its question in the middle of the screen, where this window would
            // hide it. No program can choose another place there.
            with_app(|app| app.welcome_waits = true);
        } else if first_run {
            open_window("welcome");
        }
        explain_refused(refused);
        if let Some(request) = request {
            answer(request);
        }
        updates::start(UPDATES);
    });
    // The recorder may still be finishing it, if boomrust was ended a moment ago.
    after(3000, || {
        // From the first recording on, the file belongs to that.
        // While recording is off, it waits until that is on again.
        let is_first = with_app(|app| app.recordings == 0);
        if is_first == Some(true) && settings().recording {
            save_leftover_recording();
        }
    });
    events::run(mt);
    APP.take();
}

/// Does what the settings say, wherever they were changed.
fn use_switches(settings: &Settings) {
    use_looks(settings);
    explain_refused(use_tools(settings));
    awake::follow(settings);
    timer::follow(settings);
    history::follow(settings);
}

/// Puts the color on top in the menu, and returns how it is copied.
fn remember_color(color: Color) -> String {
    let settings = settings();
    let format = settings.copies_colors_as();
    // The magnifier copies colors with the tool off too, but then there is no menu for them.
    if settings.tools().color_picker {
        with_app(|app| {
            app.picked.add(color);
            app.tray.show_colors(app.picked.lines(format));
            app.tell_main(&ToWindow::Colors(app.picked.all().to_vec()));
        });
    }
    format.write(color)
}

fn copy_from_menu(text: &str) {
    match clipboard::copy_text(text) {
        Ok(()) => tell(&format!("Copied {text}")),
        Err(reason) => say("The color could not be copied", reason),
    }
}

fn use_looks(settings: &Settings) {
    log::turn(settings.log);
    with_app(|app| {
        app.tray.show_switches(settings);
        app.tray
            .show_colors(app.picked.lines(settings.copies_colors_as()));
    });
    updates::look_if_due();
}

/// Starts what the tools need that were turned on, and ends all that the others had running.
/// Returns the shortcuts that do not work, with the reason.
fn use_tools(settings: &Settings) -> Vec<(Purpose, String)> {
    let tools = settings.tools();
    let refused = with_app(|app| {
        if app.tools.replace(tools) == Some(tools) {
            return Vec::new();
        }
        app.tray.show_tools(tools);
        if !tools.color_picker {
            app.picked = Picked::default();
            app.tray.show_colors(Lines::default());
        }
        if let Capture::CountingDown(_, then, _) = app.capture
            && !settings.is_on(then.tool())
        {
            app.capture = Capture::Idle;
            app.notice = None;
        }
        let refused = app.shortcuts.follow(settings);
        let shortcuts = app.shortcuts.active.iter().flatten().count();
        let listeners = usize::from(app.shortcuts.binding.is_some());
        timing::tell_in_use(shortcuts, listeners);
        refused
    });
    if !tools.screenshots {
        cancel_scrolling();
    }
    if !tools.recording {
        stop_recording(false);
        end_window("record");
    }
    if !tools.snap_windows {
        snap::forget();
    }
    if !tools.draw_on_screen {
        end_drawing();
    }
    let last = with_app(|app| app.last_saved.clone()).flatten();
    library::follow(tools.list_captures, last.as_deref());
    refused.unwrap_or_default()
}

/// A window shows the reasons next to the shortcuts, where the user can change them.
fn explain_refused(refused: Vec<(Purpose, String)>) {
    if refused.is_empty() {
        return;
    }
    let shows_shortcuts = |kind: &str| matches!(kind, "settings" | "welcome");
    if with_app(|app| app.windows.iter().any(|(_, kind)| shows_shortcuts(kind))) == Some(false) {
        open_window("settings");
    }
    with_app(|app| {
        for (window, _) in app.windows.iter().filter(|(_, kind)| shows_shortcuts(kind)) {
            for (purpose, reason) in &refused {
                window.send(&ToWindow::ShortcutFailed(*purpose, reason.clone()));
            }
        }
    });
}

/// Changes a setting from the menu or while capturing.
fn set_switch(switch: Switch, on: bool) {
    if let Err(reason) = system::settings_file().save(&Change::Switch(switch, on)) {
        say("The setting could not be saved", reason);
    }
    settings_changed();
}

/// They were changed outside the settings window.
fn settings_changed() {
    use_switches(&settings());
    with_app(|app| {
        for (window, _) in app
            .windows
            .iter()
            .filter(|(_, kind)| matches!(*kind, "settings" | "main"))
        {
            window.send(&ToWindow::SettingsChanged);
        }
    });
}

/// Does what the command line asks.
fn answer(request: Request) {
    // They may have been changed by hand.
    let settings = settings();
    use_switches(&settings);
    if let Some(tool) = request.tool()
        && !settings.is_on(tool)
    {
        let title = format!("{} is off", tool.tool_name());
        return say(title, "Turn it on under Tools in boomrust's settings.");
    }
    match request {
        // Without options it is like the main shortcut.
        Request::Capture(Then::Choose) => start_capture(),
        Request::Capture(then) => start_capture_for(then),
        Request::Awake(wish) => awake::answer(wish),
        Request::Timer(wish) => timer::answer(wish),
        Request::History => show_history(Source::Copied),
        Request::Change => show_area(Request::Change),
        Request::Colors => show_area(Request::Colors),
        Request::Places => show_area(Request::Places),
        Request::Ports => show_area(Request::Ports),
        Request::Rename => show_area(Request::Rename),
        Request::Password => show_area(Request::Password),
        Request::Convert => show_area(Request::Convert),
        Request::Search => show_tool("search"),
        Request::Snippets => show_tool("snippets"),
        Request::Monitor => show_area(Request::Monitor),
        Request::Draw => draw(),
        Request::Snap(place) => snap(place),
        Request::Recent => show_history(Source::Recent),
        Request::Trim(path) => trim(path),
        Request::Edit(path) => {
            if let Some(window) = open_window("file") {
                window.send(&ToWindow::Open(path));
            }
        }
        Request::Open => run_command_now(Command::OpenImage),
        // Where there is no icon, a click on boomrust among the programs stops a recording.
        Request::Home => {
            if with_app(|app| std::mem::take(&mut app.welcome_waits)) == Some(true) {
                open_window("welcome");
            } else if !stop_recording(false) {
                run_command_now(Command::Home);
            }
        }
        Request::Settings => run_command_now(Command::Settings),
        Request::Clipboard => run_command_now(Command::EditClipboard),
        Request::Quit => quit(),
    }
}

/// Waits for a recording, so that no video is lost.
fn quit() {
    if !stop_recording(true) {
        history::quit();
        events::quit();
    }
}

fn after(milliseconds: u64, work: impl FnOnce() + 'static) {
    events::after(milliseconds, || {
        work();
        show_waiting();
    });
}

fn run_soon(work: impl FnOnce() + Send + 'static) {
    events::on_main_thread(|| {
        work();
        show_waiting();
    });
}

/// Shows a message, but not in the middle of a capture or on top of another dialog.
fn say(title: impl Into<String>, text: impl Into<String>) {
    let message = (title.into(), text.into());
    with_app(|app| app.waiting.push(message));
    show_waiting();
}

fn show_waiting() {
    while !dialog::is_open()
        && let Some(Some((title, text))) = with_app(|app| {
            let is_free = matches!(app.capture, Capture::Idle) && !app.waiting.is_empty();
            is_free.then(|| app.waiting.remove(0))
        })
    {
        dialog::error_soon(&title, &text);
    }
    bring_back();
    updates::go_on();
}

/// The main window has gone away for something that looks at the screen.
fn rest(id: u32) {
    with_app(|app| {
        if app
            .windows
            .iter()
            .any(|(window, kind)| window.id == id && *kind == "main")
        {
            app.resting_for = Some(app.windows.iter().map(|(window, _)| window.id).collect());
        }
    });
}

/// Shows the main window again once that has ended, and everything that came of it, such as an editor.
fn bring_back() {
    if dialog::is_open() {
        return;
    }
    with_app(|app| {
        let Some(before) = &app.resting_for else {
            return;
        };
        let has_new = app
            .windows
            .iter()
            // A card is above all windows and in nobody's way.
            .any(|(window, kind)| *kind != "card" && !before.contains(&window.id));
        let is_busy = !matches!(app.capture, Capture::Idle)
            || app.asked.is_some()
            || app.recording.is_some()
            || app.scrolling.is_some();
        if has_new || is_busy {
            return;
        }
        app.resting_for = None;
        for (window, _) in app.windows.iter().filter(|(_, kind)| *kind == "main") {
            window.send(&ToWindow::Resume);
        }
    });
}

fn run_command(command: Command) {
    run_soon(move || run_command_now(command));
}

fn run_command_now(command: Command) {
    // The menu fades out and would end up in the picture.
    const MENU_FADE: u64 = 250;
    match command {
        Command::Capture => after(MENU_FADE, start_capture),
        Command::CaptureIn(seconds) => count_down(seconds, settings().then),
        Command::Record => after(MENU_FADE, || start_capture_for(Then::Record)),
        Command::PickColor => after(MENU_FADE, || start_capture_for(Then::Color)),
        Command::Measure => after(MENU_FADE, || start_capture_for(Then::Measure)),
        Command::CopyText => after(MENU_FADE, || start_capture_for(Then::Text)),
        Command::Awake(wish) => awake::answer(wish),
        Command::Timer(wish) => timer::answer(wish),
        Command::AwakeUntil => awake::until(settings().awake_until),
        Command::History => show_history(Source::Copied),
        Command::ChangeText => show_area(Request::Change),
        Command::Ports => show_area(Request::Ports),
        Command::Rename => show_area(Request::Rename),
        Command::Password => show_area(Request::Password),
        Command::Convert => show_area(Request::Convert),
        Command::Search => show_tool("search"),
        Command::Snippets => show_tool("snippets"),
        Command::Monitor => show_area(Request::Monitor),
        Command::Draw => draw(),
        Command::Recent => show_history(Source::Recent),
        Command::Trim => trim(None),
        Command::CopyColor(at) => {
            if let Some(color) = with_app(|app| app.picked.get(at)).flatten() {
                copy_from_menu(&remember_color(color));
            }
        }
        Command::CopyContrast => {
            if let Some(ratio) = with_app(|app| app.picked.contrast()).flatten() {
                copy_from_menu(&ratio);
            }
        }
        Command::ClearHistory => {
            history::act(Source::Copied, Act::Clear);
        }
        Command::OpenImage => {
            open_window("open");
        }
        Command::EditClipboard => {
            open_window("clipboard");
        }
        Command::ShowLastSaved => {
            if let Some(path) = with_app(|app| app.last_saved.clone()).flatten() {
                if path.exists() {
                    system::show_in_files(&path);
                } else {
                    dialog::error_soon(
                        "The file is gone",
                        "The last saved file was moved or deleted.",
                    );
                }
            }
        }
        Command::Home => {
            open_window("main");
        }
        Command::Settings => {
            open_window("settings");
        }
        Command::Tools => {
            open_window("tools");
        }
        Command::ClosePins => {
            let pins = with_app(|app| {
                app.tray.enable_close_pins(false);
                std::mem::take(&mut app.pins)
            });
            // Closing windows can send events, which need the app's state.
            drop(pins);
        }
        Command::Switch(switch) => set_switch(switch, !settings().is_on(switch)),
        Command::Update => updates::answer(update::Wish::Update),
        Command::Quit => quit(),
    }
}

// Settings

/// The settings as they are now. Reading them takes far less than a millisecond, so hand
/// edits count from the next capture on.
fn settings() -> Settings {
    let loaded = system::settings_file().load();
    if loaded.problem.is_some() {
        let problem = loaded.problem;
        run_soon(move || report_problem(problem));
    }
    loaded.settings
}

fn report_problem(problem: Option<String>) {
    let Some(problem) = problem else {
        return;
    };
    let is_new = with_app(|app| {
        let is_new = app.known_problem.as_ref() != Some(&problem);
        app.known_problem = Some(problem.clone());
        is_new
    });
    if is_new == Some(true) {
        say("Some settings can't be used", problem);
    }
}

// The global shortcut

struct Shortcuts {
    keeper: Keeper,
    /// What the desktop calls the keys, if it keeps them.
    bound: desktop_keys::Bound,
    /// While it exists, the desktop tells about them.
    binding: Option<desktop_keys::Binding>,
    /// What listens for them, or why nothing can.
    keys: Result<Keys, String>,
    /// One for each `Purpose`.
    active: [Option<HotKey>; Purpose::COUNT],
    /// A new shortcut that waits for the user to press it once, and the window that asked.
    trying: Option<(HotKey, Purpose, WindowLink)>,
    /// The window in which the user is choosing new keys. The shortcut is off until then.
    paused_by: Option<u32>,
}

impl Shortcuts {
    fn new() -> Self {
        let keeper = desktop_keys::keeper();
        let handler = shortcuts::Handler {
            pressed: shortcut_pressed,
            changed: keyboard_changed,
            ended: events::quit,
        };
        Self {
            // On Wayland, X11 knows only the keys pressed in some programs.
            keys: match keeper {
                Keeper::Boomrust => Keys::listen(handler),
                _ => Err("The desktop keeps the shortcuts.".into()),
            },
            keeper,
            bound: Default::default(),
            binding: None,
            active: Default::default(),
            trying: None,
            paused_by: None,
        }
    }

    fn tell(&self, window: &WindowLink) {
        if self.keeper == Keeper::Desktop {
            for (purpose, keys) in Purpose::ALL.into_iter().zip(&self.bound) {
                window.send(&ToWindow::ShortcutIs(purpose, keys.clone()));
            }
        }
    }

    /// Uses the shortcuts of the tools that are on, and no others. Returns those that do not work,
    /// with the reason. The ones that are in use already stay as they are.
    fn follow(&mut self, settings: &Settings) -> Vec<(Purpose, String)> {
        match self.keeper {
            Keeper::Boomrust => {}
            Keeper::Desktop => {
                let handler = desktop_keys::Handler {
                    pressed: capture_for,
                    bound: shortcuts_bound,
                };
                self.binding = desktop_keys::bind(settings, self.binding.take(), handler);
                if self.binding.is_none() {
                    self.bound = Default::default();
                }
                return Vec::new();
            }
            // The windows explain what to do.
            Keeper::User => return Vec::new(),
        }
        let mut refused = Vec::new();
        for purpose in Purpose::ALL {
            let Some(shortcut) = settings.active_shortcut(purpose) else {
                self.drop(purpose);
                continue;
            };
            if self.active[purpose as usize].is_some() {
                continue;
            }
            let same = Purpose::ALL.into_iter().find(|other| {
                self.active[*other as usize].is_some()
                    && settings.shortcut_for(*other) == Some(shortcut)
            });
            let key = match same {
                Some(other) => Err(other.uses_it()),
                None => self.register(shortcut),
            };
            match key {
                Ok(key) => {
                    // It starts when the user has chosen the new keys.
                    if self.paused_by.is_some() {
                        self.unregister(&key);
                    }
                    self.active[purpose as usize] = Some(key);
                }
                Err(reason) => refused.push((purpose, reason)),
            }
        }
        refused
    }

    fn register(&self, shortcut: Shortcut) -> Result<HotKey, String> {
        let keys = self.keys.as_ref().map_err(Clone::clone)?;
        let key = keys.find(shortcut)?;
        keys.turn_on(&key)?;
        Ok(key)
    }

    fn turn_on(&self, key: &HotKey) {
        if let Ok(keys) = &self.keys {
            let _ = keys.turn_on(key);
        }
    }

    fn unregister(&self, key: &HotKey) {
        if let Ok(keys) = &self.keys {
            keys.turn_off(key);
        }
    }

    fn pause(&mut self, window: u32) {
        if self.paused_by.is_none() {
            for active in self.active.iter().flatten() {
                self.unregister(active);
            }
        }
        self.paused_by = Some(window);
    }

    /// Goes back to the shortcut from before, unless another window has taken over.
    fn resume(&mut self, window: u32) {
        if self.paused_by != Some(window) {
            return;
        }
        if let Some((key, ..)) = self.trying.take() {
            self.unregister(&key);
        }
        self.go_on();
    }

    fn go_on(&mut self) {
        for active in self.active.iter().flatten() {
            self.turn_on(active);
        }
        self.paused_by = None;
    }

    fn try_out(&mut self, purpose: Purpose, shortcut: Shortcut, window: WindowLink) {
        if let Some((key, ..)) = self.trying.take() {
            self.unregister(&key);
        }
        self.pause(window.id);
        let key = self.register(shortcut).and_then(|key| {
            let other = Purpose::ALL.into_iter().find(|other| {
                *other != purpose && self.active[*other as usize].as_ref() == Some(&key)
            });
            if let Some(other) = other {
                self.unregister(&key);
                return Err(other.uses_it());
            }
            Ok(key)
        });
        match key {
            Ok(key) => {
                window.send(&ToWindow::ShortcutReady);
                self.trying = Some((key, purpose, window));
            }
            Err(reason) => {
                window.send(&ToWindow::ShortcutRefused(reason));
                self.resume(window.id);
            }
        }
    }

    fn keep(&mut self) {
        if let Some((key, purpose, _)) = self.trying.take() {
            // It is registered already, and all others are not.
            self.active[purpose as usize] = None;
            self.go_on();
            self.active[purpose as usize] = Some(key);
        }
    }

    fn drop(&mut self, purpose: Purpose) {
        if let Some(key) = self.active[purpose as usize].take()
            && self.paused_by.is_none()
        {
            self.unregister(&key);
        }
    }
}

/// The desktop says which keys it has for boomrust.
fn shortcuts_bound(bound: desktop_keys::Bound) {
    with_app(|app| {
        app.shortcuts.bound = bound;
        for (window, kind) in &app.windows {
            if is_about_shortcuts(kind) {
                app.shortcuts.tell(window);
            }
        }
    });
    if with_app(|app| std::mem::take(&mut app.welcome_waits)) == Some(true) {
        open_window("welcome");
    }
}

/// Whether the desktop asks for the shortcuts, so that `shortcuts_bound` follows.
fn asks_first() -> bool {
    with_app(|app| app.shortcuts.keeper == Keeper::Desktop) == Some(true)
}

fn is_about_shortcuts(window: &str) -> bool {
    matches!(window, "settings" | "welcome")
}

/// The letters have moved to other keys.
fn keyboard_changed() {
    let settings = settings();
    let is_paused = with_app(|app| {
        let shortcuts = &mut app.shortcuts;
        if shortcuts.paused_by.is_some() {
            return true;
        }
        for active in std::mem::take(&mut shortcuts.active).iter().flatten() {
            shortcuts.unregister(active);
        }
        if let Ok(keys) = &shortcuts.keys {
            keys.update();
        }
        false
    });
    match is_paused {
        Some(true) => after(3000, keyboard_changed),
        _ => drop(with_app(|app| app.shortcuts.follow(&settings))),
    }
}

fn shortcut_pressed(code: u8, held: u16) {
    let purpose = with_app(|app| {
        if let Some((key, _, window)) = &app.shortcuts.trying
            && key.is(code, held)
        {
            window.send(&ToWindow::ShortcutArrived);
            return None;
        }
        let active = &app.shortcuts.active;
        let has_key = |purpose: &Purpose| {
            let key = active[*purpose as usize].as_ref();
            key.is_some_and(|key| key.is(code, held))
        };
        Purpose::ALL.into_iter().find(has_key)
    });
    if let Some(Some(purpose)) = purpose {
        capture_for(purpose, None);
    }
}

/// Someone pressed the shortcut for this.
fn capture_for(purpose: Purpose, token: Option<String>) {
    run_soon(move || {
        let settings = settings();
        // KDE keeps the keys of a tool that is off as long as another one is on.
        if !settings.is_on(purpose.tool()) {
            return;
        }
        let Some(then) = settings.then_for(purpose) else {
            return match purpose {
                Purpose::Change => show_area(Request::Change),
                Purpose::Ports => show_area(Request::Ports),
                Purpose::Convert => show_area(Request::Convert),
                Purpose::Search => show_tool("search"),
                Purpose::Snippets => show_tool("snippets"),
                Purpose::Monitor => show_area(Request::Monitor),
                Purpose::Draw => draw(),
                _ => match purpose.place() {
                    Some(place) => snap(place),
                    None => show_history(Source::Copied),
                },
            };
        };
        let delay = settings.delay_for(purpose);
        let is_idle = with_app(|app| {
            matches!(app.capture, Capture::Idle)
                && app.recording.is_none()
                && app.scrolling.is_none()
        });
        // The shortcut also stops a recording or a countdown, and that at once.
        if delay > 0 && is_idle == Some(true) {
            count_down(delay, then);
        } else {
            start_capture_with(then, token);
        }
    });
}

/// Moves the window in front.
fn snap(place: Place) {
    // Seeing the window move is enough, but nothing happening needs a reason.
    if let Err(reason) = snap::snap(place) {
        tell_always(&reason);
    }
}

// Windows

const HANDLER: link::Handler = link::Handler {
    message: |id, message| run_soon(move || window_message(id, message)),
    pin: |picture| {
        run_soon(move || pin_picture(picture, None));
    },
    closed: |id, well| run_soon(move || window_closed(id, well)),
};

/// Opens the window that cuts the beginning and the end off this video, or off the last one.
fn trim(path: Option<PathBuf>) {
    let path = path.or_else(|| with_app(|app| app.last_video.clone()).flatten());
    let problem = match &path {
        None => Some(("There is no recording yet", "Record something first.")),
        Some(path) if !path.exists() => Some((
            "The recording is gone",
            "It was moved or deleted. \"boomrust trim\" and its path opens it from another place.",
        )),
        Some(_) => None,
    };
    if let Some((title, text)) = problem {
        dialog::error_soon(title, text);
    } else if let (Some(path), Some(window)) = (path, open_window("trim")) {
        window.send(&ToWindow::Open(path));
    }
}

fn open_window(kind: &'static str) -> Option<WindowLink> {
    end_drawing();
    let start = kind;
    let (kind, wish) = match kind {
        "tools" => ("settings", ToWindow::ShowTools),
        kind => (kind, ToWindow::ComeForward),
    };
    // One settings window is enough.
    let only_one = matches!(
        kind,
        "main" | "settings" | "welcome" | "history" | "recent" | "search" | "snippets"
    );
    let open = with_app(|app| {
        let mut open = app.windows.iter().filter(|_| only_one);
        let window = open.find(|(_, open)| *open == kind);
        window.map(|(window, _)| window.send(&wish))
    });
    if open.flatten().is_some() {
        return None;
    }
    match link::open(start, HANDLER) {
        Ok(window) => {
            with_app(|app| {
                if is_about_shortcuts(kind) {
                    app.shortcuts.tell(&window);
                }
                app.windows.push((window.clone(), kind));
                if kind == "draw" {
                    app.tray.show_drawing(true);
                }
            });
            if kind == "settings" {
                window.send(&ToWindow::Update(updates::stage()));
            }
            if kind == "main" {
                window.send(&running::now());
                let colors = with_app(|app| app.picked.all().to_vec());
                window.send(&ToWindow::Colors(colors.unwrap_or_default()));
                for source in Source::ALL {
                    if let Some((key, entries)) = history::list(source) {
                        window.send_history(source, key, entries);
                    }
                }
            }
            Some(window)
        }
        Err(reason) => {
            dialog::error_soon("The window could not be opened", &reason);
            None
        }
    }
}

fn prepare_editor() {
    let is_needed =
        with_app(|app| matches!(app.capture, Capture::Selecting(_)) && app.next_editor.is_none());
    if is_needed == Some(true) {
        // A failure shows up when the editor is really wanted.
        if let Ok(window) = link::open("editor", HANDLER) {
            with_app(|app| app.next_editor = Some(window));
        }
    }
}

fn open_editor(ready: Option<WindowLink>, picture: Picture) {
    end_drawing();
    timing::mark("editor requested");
    match ready.map_or_else(|| link::open("editor", HANDLER), Ok) {
        Ok(window) => {
            window.send_picture(picture);
            with_app(|app| app.windows.push((window, "editor")));
        }
        Err(reason) => dialog::error_soon("The editor could not be opened", &reason),
    }
}

// Pinned pictures

/// Without a place, it goes to the middle of the screen.
fn pin_picture(picture: Picture, place: Option<(PointRect, f64)>) {
    let number = with_app(|app| {
        app.timer += 1;
        app.timer
    })
    .unwrap_or_default();
    log::size("pinned", picture.size());
    let done = |number, wish, picture| {
        pin_wish(number, wish, picture);
        show_waiting();
    };
    match Pin::new(number, picture, place, done) {
        Ok(pin) => {
            with_app(|app| {
                app.pins.push(pin);
                app.tray.enable_close_pins(true);
            });
        }
        Err(reason) => say("The picture could not be pinned", reason),
    }
}

fn pin_wish(number: u32, wish: pin::Wish, picture: Option<Picture>) {
    let Some(picture) = picture else {
        with_app(|app| {
            app.pins.retain(|pin| pin.number != number);
            app.tray.enable_close_pins(!app.pins.is_empty());
        });
        return;
    };
    let done = match wish {
        pin::Wish::Edit => {
            open_editor(None, picture);
            Ok(None)
        }
        // Another dialog is in the way.
        pin::Wish::Save if dialog::is_open() => Ok(None),
        pin::Wish::Save => save(&picture).map(|path| path.map(|path| ("Saved", Some(path)))),
        _ => clipboard::copy_picture(&picture).map(|()| Some(("Copied", None))),
    };
    match done {
        Ok(Some((text, path))) => is_done(text, path),
        Ok(None) => {}
        Err(reason) => say("That did not work", reason),
    }
}

fn window_message(id: u32, message: FromWindow) {
    match message {
        FromWindow::Restart => return restart(),
        FromWindow::SettingsChanged => {
            use_switches(&settings());
            with_app(|app| {
                // The other one shows them as well.
                let others = app.windows.iter().filter(|(window, kind)| {
                    window.id != id && matches!(*kind, "settings" | "main")
                });
                for (window, _) in others {
                    window.send(&ToWindow::SettingsChanged);
                }
            });
            return;
        }
        // It closes now, and would end up in the picture.
        FromWindow::Do(request) => {
            return after(CLOSING, move || {
                rest(id);
                answer(request);
            });
        }
        FromWindow::Now(request) => return answer(request),
        FromWindow::Tools => return run_command_now(Command::Tools),
        FromWindow::Record => return start_asked(),
        FromWindow::Quit => return quit(),
        FromWindow::Saved(ref path) => picture_is_out(Some(path.clone())),
        FromWindow::Copied => return picture_is_out(None),
        FromWindow::Update(wish) => return updates::answer(wish),
        FromWindow::History(source, act) => {
            if let Act::Edit(id) = act {
                return edit_kept(source, id);
            }
            let refused = history::act(source, act);
            with_app(|app| {
                let window = app.windows.iter().find(|(window, _)| window.id == id);
                if let (Some((window, _)), Some(reason)) = (window, refused) {
                    window.send(&ToWindow::HistoryRefused(reason));
                }
            });
            return;
        }
        _ => {}
    }
    with_app(|app| match message {
        FromWindow::Saved(path) | FromWindow::Trimmed(path) => app.saved(path),
        FromWindow::Forget(path) => {
            match path {
                Some(path) => library::forget(&path),
                None => library::clear(),
            }
            app.tell_main(&ToWindow::Captures);
        }
        FromWindow::PauseShortcut => app.shortcuts.pause(id),
        FromWindow::TryShortcut(purpose, shortcut) => {
            if let Some((window, _)) = app.windows.iter().find(|(window, _)| window.id == id) {
                app.shortcuts.try_out(purpose, shortcut, window.clone());
            }
        }
        FromWindow::KeepShortcut => app.shortcuts.keep(),
        FromWindow::ResumeShortcut => app.shortcuts.resume(id),
        FromWindow::DropShortcut(purpose) => app.shortcuts.drop(purpose),
        FromWindow::Restart
        | FromWindow::SettingsChanged
        | FromWindow::Copied
        | FromWindow::Update(_)
        | FromWindow::History(..)
        | FromWindow::Do(_)
        | FromWindow::Now(_)
        | FromWindow::Tools
        | FromWindow::Record
        | FromWindow::Quit
        | FromWindow::Pin => {}
    });
}

fn window_closed(id: u32, well: bool) {
    let was_open = with_app(|app| {
        if app.next_editor.as_ref().is_some_and(|next| next.id == id) {
            app.next_editor = None;
        }
        let Some(at) = app.windows.iter().position(|(window, _)| window.id == id) else {
            return false;
        };
        match app.windows.remove(at).1 {
            "draw" => app.tray.show_drawing(false),
            // The user decided against it.
            "record" => {
                app.asked.take_if(|asked| !asked.is_starting);
            }
            _ => {}
        }
        // It may have closed while waiting for a key.
        app.shortcuts.resume(id);
        true
    });
    if !well && was_open == Some(true) {
        say(
            "A boomrust window stopped unexpectedly",
            "Changes in that window that were not saved are lost.",
        );
    }
}

/// Starts a new copy, which waits until this one has quit.
fn restart() {
    let started = std::env::current_exe()
        .and_then(|program| Process::new(program).arg("--after-restart").spawn());
    match started {
        Ok(_) => quit(),
        Err(error) => dialog::error_soon(
            "boomrust could not restart",
            &format!("Quit it and open it again.\n\n{}", files::reason(&error)),
        ),
    }
}

// Updates

/// Shows what was copied before, or the last captures.
fn show_history(source: Source) {
    if with_app(|app| matches!(app.capture, Capture::Selecting(_))) == Some(true) {
        return;
    }
    if let Some(reason) = history::problem(source) {
        return (HISTORY.failed)(source, reason);
    }
    if let Some(window) = open_window(source.window())
        && let Some((key, entries)) = history::list(source)
    {
        window.send_history(source, key, entries);
    }
}

/// Starts drawing on the screen, or ends it. So the line of the menu, the shortcut and the command are all a way
/// out, also when the window for drawing doesn't listen to the keyboard.
fn draw() {
    if end_drawing() {
        return;
    }
    if let Some(problem) = drawing::problem_now() {
        return say("You can't draw on the screen here", format!("{problem}."));
    }
    show_tool("draw");
}

/// Takes the drawing away, if there is one. Everything that boomrust shows would be below it, so this comes
/// before each window and dialog.
pub fn end_drawing() -> bool {
    let window = with_app(|app| {
        let at = app.windows.iter().position(|(_, kind)| *kind == "draw")?;
        app.tray.show_drawing(false);
        Some(app.windows.remove(at).0)
    });
    let window = window.flatten();
    if let Some(window) = &window {
        window.end();
    }
    window.is_some()
}

/// On Wayland, two that want the keyboard at the same time are a matter of luck: Sway 1.9 leaves it to the older one,
/// and KDE 6 does not give it back later. So the drawing takes its windows away while the capture screen
/// covers everything. The frozen picture shows it anyway.
fn rest_drawing(is_covered: bool) {
    if !system::has_wayland() {
        return;
    }
    with_app(|app| {
        if let Some((window, _)) = app.windows.iter().find(|(_, kind)| *kind == "draw") {
            window.send(&if is_covered {
                ToWindow::Rest
            } else {
                ToWindow::Resume
            });
        }
    });
}

/// Shows the window of a tool that finds everything it needs itself.
fn show_tool(kind: &'static str) {
    if with_app(|app| matches!(app.capture, Capture::Selecting(_))) != Some(true) {
        open_window(kind);
    }
}

/// Opens the main window where this is done.
fn show_area(request: Request) {
    show_tool("main");
    with_app(|app| app.tell_main(&ToWindow::Show(request)));
}

/// Opens a picture of the history in the editor. The new process reads the file, not this one.
fn edit_kept(source: Source, id: u64) {
    if let Some((key, entries)) = history::only(source, id)
        && let Some(window) = open_window(source.editor())
    {
        window.send_history(source, key, entries);
    }
}

const HISTORY: history::Host = history::Host {
    run_soon: |work| run_soon(work),
    changed: |source| {
        let open = with_app(|app| {
            let all = app.windows.iter();
            let some = all.filter(|(_, kind)| *kind == source.window() || *kind == "main");
            some.cloned().collect::<Vec<_>>()
        });
        for (window, kind) in open.unwrap_or_default() {
            match history::list(source) {
                Some((key, entries)) => window.send_history(source, key, entries),
                // The tool was turned off, and the main window has heard that already.
                None if kind == "main" => {}
                None => window.send(&ToWindow::Close),
            }
        }
    },
    failed: |source, reason| say(source.trouble(), reason),
};

/// Shows what a tool has done. A countdown or a capture keeps its place on the screen, and the menu says it
/// as well.
fn tell_if_free(text: &str) {
    if with_app(|app| matches!(app.capture, Capture::Idle)) == Some(true) {
        tell(text);
    }
}

const AWAKE: awake::Host = awake::Host {
    show: |awake| {
        with_app(|app| {
            app.tray.show_awake(awake);
            app.tell_main(&running::now());
        });
    },
    tell: tell_if_free,
    failed: |reason| say("The computer can't be kept awake", reason),
};

const TIMER: timer::Host = timer::Host {
    show: |timer| {
        with_app(|app| {
            app.tray.show_timer(timer);
            app.tell_main(&running::now());
        });
    },
    tell: tell_if_free,
    ring: |message| {
        // Also without the sounds of captures. Nobody looks at the screen all the time.
        system::play_alarm();
        say("Time is up", message);
    },
};

const UPDATES: updates::Host = updates::Host {
    run_soon: |work| run_soon(work),
    after: |milliseconds, work| after(u64::from(milliseconds), work),
    is_allowed: || settings().updates,
    is_busy: || {
        let is_busy = with_app(|app| {
            !matches!(app.capture, Capture::Idle)
                || app.asked.is_some()
                || app.recording.is_some()
                || app.scrolling.is_some()
                || app.next_editor.is_some()
                || !app.pins.is_empty()
                || !app.waiting.is_empty()
                // These hold nothing of the user's, and close with the icon.
                || app.windows.iter().any(|(_, kind)| !matches!(*kind, "main" | "settings" | "welcome"))
        });
        // A restart would also let the computer sleep, and forget what was copied.
        is_busy != Some(false)
            || dialog::is_open()
            || awake::is_running()
            || timer::is_running()
            || history::has_unsaved()
    },
    show: |stage| {
        with_app(|app| {
            app.tray.show_update(stage);
            for (window, _) in app.windows.iter().filter(|(_, kind)| *kind == "settings") {
                window.send(&ToWindow::Update(stage.clone()));
            }
        });
    },
    failed: |reason| {
        // The settings window shows it itself.
        let is_shown = with_app(|app| app.windows.iter().any(|(_, kind)| *kind == "settings"));
        if is_shown != Some(true) {
            say("boomrust could not be updated", reason);
        }
    },
    updated: |version| {
        let text = format!("boomrust is now version {version}");
        after(1000, move || {
            tell(&text);
        });
    },
    restart,
};

// Capturing

fn count_down(seconds: u32, then: Then) {
    let number = with_app(|app| {
        if !matches!(app.capture, Capture::Idle) || dialog::is_open() {
            return None;
        }
        app.timer += 1;
        app.capture = Capture::CountingDown(seconds, then, app.timer);
        Some(app.timer)
    });
    if let Some(Some(number)) = number {
        tick(number);
    }
}

fn tick(number: u32) {
    let finished = with_app(|app| {
        let Capture::CountingDown(left, then, current) = app.capture else {
            return None;
        };
        if current != number {
            return None;
        }
        // A notice from before does not take the number away when its time is over.
        app.timer += 1;
        if left == 0 {
            app.notice = None;
            app.capture = Capture::Idle;
            return Some(then);
        }
        app.notice = Some(Notice::show(
            &format!("Capture in {left}"),
            app.notice.take(),
        ));
        app.capture = Capture::CountingDown(left - 1, then, number);
        after(1000, move || tick(number));
        None
    });
    if let Some(Some(then)) = finished {
        // Give the last number time to leave the screen. Most desktops let it fade out.
        after(300, move || start_capture_for(then));
    }
}

fn start_capture() {
    start_capture_for(settings().then);
}

fn start_capture_for(then: Then) {
    start_capture_with(then, None);
}

/// The token lets the capture screen have the keyboard on desktops that are strict about that.
fn start_capture_with(then: Then, token: Option<String>) {
    if end_card() {
        return after(CLOSING, move || start_capture_with(then, token));
    }
    timing::mark("trigger");
    if !then.only_reads() && (finish_scrolling() || stop_recording(false)) {
        return;
    }
    // A dialog would be in the picture, and under the capture screen.
    if dialog::is_open() {
        return;
    }
    let is_free = with_app(|app| match app.capture {
        Capture::Idle => true,
        Capture::CountingDown(..) => {
            // The shortcut ends a countdown.
            app.capture = Capture::Idle;
            app.notice = None;
            false
        }
        Capture::Selecting(_) => false,
    });
    if is_free != Some(true) {
        return;
    }
    with_app(|app| app.notice = None);
    let handler = select::Handler {
        news: |news, picture| {
            selected(news, picture);
            show_waiting();
        },
        closed: |well| {
            rest_drawing(false);
            selecting_ended(well);
            show_waiting();
        },
    };
    match Selecting::start(then, token, handler) {
        Ok(selecting) => {
            with_app(|app| app.capture = Capture::Selecting(selecting));
            // They may have been changed by hand. This also reports problems with the file.
            use_switches(&settings());
        }
        Err(reason) => say("The screen could not be captured", reason),
    }
}

fn selecting_ended(well: bool) {
    let was_open = with_app(|app| {
        // If the editor is not needed, dropping it closes its pipe, and that ends it.
        app.next_editor = None;
        let before = std::mem::replace(&mut app.capture, Capture::Idle);
        matches!(before, Capture::Selecting(_))
    });
    if !well && was_open == Some(true) {
        say(
            "The capture stopped unexpectedly",
            "Try again. Nothing was copied or saved.",
        );
    }
}

/// The capture screen is done, so the next one can start.
fn end_selecting() {
    with_app(|app| app.capture = Capture::Idle);
}

/// Where the last thing was that was copied from the screen.
fn near() -> Near {
    with_app(|app| app.near).unwrap_or_default()
}

/// Does what the user wants with the selection.
fn selected(news: News, picture: Option<Picture>) {
    let (wish, place, scale) = match news {
        News::Near(near) => {
            with_app(|app| app.near = near);
            return;
        }
        News::Open => return rest_drawing(true),
        News::Selected => return prepare_editor(),
        News::SettingsChanged => return settings_changed(),
        News::Failed(reason) => {
            end_selecting();
            return say("The screen could not be captured", reason);
        }
        News::Record(order) => {
            end_selecting();
            return ask_recording(&order, near());
        }
        News::Scroll(order) => {
            end_selecting();
            return start_scrolling(&order);
        }
        News::Color(color) => {
            let name = remember_color(color);
            end_selecting();
            return match clipboard::copy_text(&name) {
                Ok(()) => {
                    // Without the tool, there is nothing more to do with it.
                    let what = settings()
                        .color_picker
                        .then(|| What::Color(name.clone(), color));
                    show_card(what, near(), &format!("Copied {name}"));
                }
                Err(reason) => say("The color could not be copied", reason),
            };
        }
        News::Measured(size) => {
            end_selecting();
            return match clipboard::copy_text(&size) {
                Ok(()) => show_card(What::of_size(&size), near(), &format!("Copied {size}")),
                Err(reason) => say("The size could not be copied", reason),
            };
        }
        News::Wish(wish, place, scale) => (wish, place, scale),
    };
    let Some(picture) = picture else {
        return;
    };
    log::size("selected", picture.size());
    let next_editor = with_app(|app| app.next_editor.take()).flatten();
    let result = match wish {
        select::Wish::Edit => {
            end_selecting();
            recent::keep(&picture);
            return open_editor(next_editor, picture);
        }
        select::Wish::Text => {
            end_selecting();
            drop(next_editor);
            return copy_text_in(picture, near());
        }
        select::Wish::Pin => {
            end_selecting();
            recent::keep(&picture);
            // It stays where it was on the screen.
            return pin_picture(picture, Some((place, scale)));
        }
        select::Wish::Copy => clipboard::copy_picture(&picture)
            .map(|()| Some(("Copied", None)))
            .map_err(|reason| ("The picture could not be copied", reason)),
        select::Wish::Save => save(&picture)
            .map(|path| path.map(|path| ("Saved", Some(path))))
            .map_err(|reason| ("The picture could not be saved", reason)),
        // A cancelled dialog does not take the copy back.
        select::Wish::Both => match clipboard::copy_picture(&picture) {
            Ok(()) => save(&picture)
                .map(|path| match path {
                    Some(path) => Some(("Copied and saved", Some(path))),
                    None => Some(("Copied", None)),
                })
                .map_err(|reason| ("The picture is copied, but could not be saved", reason)),
            Err(reason) => Err(("The picture could not be copied", reason)),
        },
    };
    match result {
        Ok(Some((done, path))) => {
            end_selecting();
            timing::mark("done");
            recent::keep(&picture);
            return is_done(done, path);
        }
        // The user changed their mind.
        Ok(None) => {}
        Err((title, reason)) => dialog::error_soon(title, &reason),
    }
    // This moment can't be captured again, so go back to the selection.
    with_app(|app| {
        app.next_editor = next_editor;
        if let Capture::Selecting(selecting) = &mut app.capture {
            selecting.show_again();
        }
    });
}

/// Copies the text or the QR code in the picture.
fn copy_text_in(picture: Picture, near: Near) {
    if settings().confirmations {
        // It stays until there is an answer.
        let timer = show_notice("Reading the text…");
        // On a Mac, the first time after an update can take 15 seconds.
        after(3000, move || {
            if with_app(|app| app.timer) == timer {
                show_notice("Still reading the text…");
            }
        });
    }
    reader::read(picture, move |answer| {
        run_soon(move || text_arrived(near, answer))
    });
}

fn text_arrived(near: Near, answer: Result<Found, String>) {
    with_app(|app| {
        app.timer += 1;
        app.notice = None;
    });
    match answer {
        Ok(found) => match found.text().map(clipboard::copy_text) {
            Some(Ok(())) => {
                let text = found.says();
                show_card(What::of_text(found), near, &text);
            }
            // Otherwise it would look as if something was copied.
            None => tell_always(&found.says()),
            Some(Err(reason)) => say("The text could not be copied", reason),
        },
        Err(reason) => say("The text could not be read", reason),
    }
}

fn is_done(text: &str, path: Option<PathBuf>) {
    if let Some(path) = &path {
        with_app(|app| app.saved(path.clone()));
    }
    tell(text);
    picture_is_out(path);
}

/// Plays the sound and runs the user's command, if there are any. Without a path, the picture
/// was copied.
fn picture_is_out(path: Option<PathBuf>) {
    let settings = settings();
    if settings.sounds {
        system::play_sound();
    }
    let Some(command) = settings.command else {
        return;
    };
    let copied = path.is_none().then(clipboard::png).flatten();
    let name = format!("{}.png", files::name_for(system::local_time()));
    std::thread::spawn(move || {
        let run = || {
            let copy = match copied {
                Some(png) => Some(system::TemporaryFile::new(&name, &png)?),
                None => None,
            };
            let path = path.or_else(|| copy.as_ref().map(|copy| copy.path.clone()));
            let path = path.ok_or("The copied picture is gone.")?;
            system::run_user_command(&command, &path)
        };
        let result = run();
        run_soon(move || command_ended(result));
    });
}

fn command_ended(result: Result<String, String>) {
    match result {
        Ok(output) => {
            if let Some(link) = command::link(&output) {
                match clipboard::copy_text(link) {
                    Ok(()) => tell("Link copied"),
                    Err(reason) => say("The link could not be copied", reason),
                }
            }
        }
        Err(reason) => say("Your command did not work", reason),
    }
}

/// Saves to the chosen folder, or asks. `None` means that the user cancelled.
fn save(picture: &Picture) -> Result<Option<PathBuf>, String> {
    let settings = settings();
    let time = system::local_time();
    let target = match &settings.folder {
        Some(folder) => Target::Folder(folder.clone(), time),
        None => {
            let name = files::name_for(time);
            let folder = settings.last_folder.as_deref();
            let Some(path) = dialog::save_path(&name, settings.format, folder) else {
                return Ok(None);
            };
            system::settings_file().remember_choice(&path, &settings);
            Target::File(path)
        }
    };
    files::save(picture, &target, settings.format, settings.jpeg_quality).map(Some)
}

// Recording

/// Shows the bar that asks what the video should have. Where nothing can be above the other windows, the
/// recording starts at once, with what was chosen last.
fn ask_recording(order: &Order, near: Near) {
    end_card();
    let bar = match drawing::problem_now() {
        None => link::open("record", HANDLER).ok(),
        Some(_) => None,
    };
    let Some(bar) = bar else {
        return start_recording(order, near);
    };
    let what = What::Ask(order.to_line());
    bar.send(&ToWindow::Card(Card { what, near }));
    with_app(|app| {
        app.windows.push((bar, "record"));
        app.asked = Some(Asked {
            order: order.clone(),
            near,
            is_starting: false,
        });
    });
}

/// The user is done with the bar. It has to be off the screen before the first picture.
fn start_asked() {
    with_app(|app| {
        let Some(asked) = &mut app.asked else {
            return;
        };
        asked.is_starting = true;
    });
    after(CLOSING, || {
        if let Some(asked) = with_app(|app| app.asked.take()).flatten() {
            start_recording(&asked.order, asked.near);
        }
    });
}

fn start_recording(order: &Order, near: Near) {
    let path = system::recording_file();
    save_leftover_recording();
    let settings = settings();
    let sounds = Sounds {
        computer: settings.record_sound,
        microphone: settings.record_microphone,
    };
    let started = with_app(|app| {
        app.recordings += 1;
        let number = app.recordings;
        app.recording = Some(Running {
            number,
            near,
            recorder: Recorder::start(
                number,
                order,
                sounds,
                settings.record_pointer,
                &path,
                |number, news| {
                    recording_news(number, news);
                    show_waiting();
                },
            )?,
            since: None,
            is_stopped: false,
            then_quit: false,
            problem: None,
        });
        app.tray.show_recording(Some(0));
        Ok::<_, String>(())
    });
    if let Some(Err(reason)) = started {
        dialog::error_soon("The recording could not start", &reason);
    }
}

fn recording_news(number: u32, news: recorder::News) {
    match news {
        recorder::News::Started => {
            with_app(|app| {
                if let Some(running) = &mut app.recording
                    && running.number == number
                {
                    running.since = Some(Instant::now());
                }
            });
            show_recording_bar(number);
            show_recorded_time(number);
        }
        recorder::News::Cancelled => {
            let ended = end_recording(number);
            let _ = std::fs::remove_file(system::recording_file());
            if ended.is_some_and(|running| running.then_quit) {
                events::quit();
            }
        }
        recorder::News::Ended(None) => recording_ended(number),
        recorder::News::Ended(problem) => {
            with_app(|app| {
                if let Some(running) = &mut app.recording
                    && running.number == number
                {
                    running.problem = running.problem.take().or(problem);
                }
            });
            // The recorder has ended, so nothing changes the file any more.
            recording_ended(number);
        }
    }
}

/// Returns false if there is no recording.
fn stop_recording(then_quit: bool) -> bool {
    end_window("recording");
    with_app(|app| {
        let Some(running) = &mut app.recording else {
            return false;
        };
        running.then_quit |= then_quit;
        running.is_stopped = true;
        running.recorder.stop();
        let number = running.number;
        // In case the file is never finished.
        after(20_000, move || recording_ended(number));
        true
    }) == Some(true)
}

/// The bar with the time and the button that stops. It goes away by itself where the video would show it.
fn show_recording_bar(number: u32) {
    let near = with_app(|app| {
        let running = app.recording.as_ref()?;
        (running.number == number && !running.is_stopped).then_some(running.near)
    });
    if let Some(near) = near.flatten()
        && drawing::problem_now().is_none()
        && let Ok(bar) = link::open("recording", HANDLER)
    {
        let what = What::Runs;
        bar.send(&ToWindow::Card(Card { what, near }));
        with_app(|app| app.windows.push((bar, "recording")));
    }
}

/// Runs once a second, only while a recording runs.
fn show_recorded_time(number: u32) {
    with_app(|app| {
        if let Some(running) = &app.recording
            && running.number == number
            && let Some(since) = running.since
        {
            let seconds = since.elapsed().as_secs();
            app.tray.show_recording(Some(seconds));
            for (bar, _) in app.windows.iter().filter(|(_, kind)| *kind == "recording") {
                bar.send(&ToWindow::Recorded(seconds));
            }
            after(1000, move || show_recorded_time(number));
        }
    });
}

/// Forgets the recording with this number.
fn end_recording(number: u32) -> Option<Running> {
    with_app(|app| {
        let ended = app.recording.take_if(|running| running.number == number);
        if ended.is_some() {
            app.tray.show_recording(None);
        }
        ended
    })
    .flatten()
}

fn recording_ended(number: u32) {
    end_window("recording");
    let Some(running) = end_recording(number) else {
        return;
    };
    let path = system::recording_file();
    if is_complete(&path) {
        if let Some(reason) = running.problem {
            let text = format!("What was recorded until then is fine.\n\n{reason}");
            dialog::error_soon("The recording stopped early", &text);
        }
        save_recording(&path);
    } else {
        let reason = running.problem;
        let reason = reason.unwrap_or_else(|| "GStreamer gave no reason.".into());
        // Nothing can play it.
        let _ = std::fs::remove_file(&path);
        dialog::error_soon("Nothing was recorded", &reason);
    }
    if running.then_quit {
        quit();
    }
}

fn is_complete(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|mut file| files::is_complete_video(&mut file))
}

/// boomrust may have been ended before the user could save a recording. An unfinished video
/// can't be played, so it is deleted.
fn save_leftover_recording() {
    let path = system::recording_file();
    if is_complete(&path) {
        save_recording(&path);
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

/// Moves a recording to the chosen folder, or asks. It is deleted only if the user says so.
fn save_recording(path: &Path) {
    let mt = main_thread();
    let name = files::name_for(system::local_time());
    let mut saved = settings()
        .folder
        .map(|folder| files::move_new(path, &folder, &name));
    loop {
        match saved {
            Some(Ok(new)) => {
                tell("Saved");
                if settings().sounds {
                    system::play_sound();
                }
                with_app(|app| app.saved(new));
                return;
            }
            Some(Err(reason)) => {
                dialog::error_soon("The recording could not be saved there", &reason);
            }
            None => {}
        }
        let settings = settings();
        let folder = settings.last_folder.as_deref();
        saved = match dialog::save_video_path(mt, &name, folder) {
            Some(new) => {
                system::settings_file().remember_choice(&new, &settings);
                Some(files::move_to(path, &new).map(|()| new))
            }
            None => {
                let keep = dialog::choose(
                    mt,
                    "Delete this recording?",
                    "It is not saved yet.",
                    "Save…",
                    "Delete",
                );
                match keep {
                    Some(true) => None,
                    Some(false) => {
                        let _ = std::fs::remove_file(path);
                        return;
                    }
                    // Nobody said that it may go.
                    None => {
                        let folder = system::pictures_folder();
                        say(
                            "The recording was kept",
                            format!("It is in {}.", folder.display()),
                        );
                        Some(files::move_new(path, &folder, &name))
                    }
                }
            }
        };
    }
}

// Scrolling

/// A page that is being captured while the user scrolls in it.
struct Scrolling {
    number: u32,
    scroller: Scroller,
    /// Desktops show it where they like, so it may lie on the area.
    hint: Option<Notice>,
}

fn start_scrolling(order: &Order) {
    let started = with_app(|app| {
        app.recordings += 1;
        let number = app.recordings;
        let scroller = Scroller::start(&order.to_line(), true, move |news| {
            events::on_main_thread(move || scrolling_news(number, news));
        })?;
        app.scrolling = Some(Scrolling {
            number,
            scroller,
            hint: None,
        });
        app.tray.show_scrolling(true);
        Ok::<_, String>(())
    });
    if let Some(Err(reason)) = started {
        say("The page could not be captured", reason);
    }
}

fn scrolling_started(number: u32) {
    scrolling_hint(&scroll::hint(settings().active_shortcut(Purpose::Choose)));
    // It has to go before the next pictures.
    after(scroll::HINT.as_millis() as u64, move || {
        with_app(|app| {
            if let Some(scrolling) = &mut app.scrolling
                && scrolling.number == number
            {
                scrolling.hint = None;
            }
        });
    });
}

/// Shows this, or nothing any more.
fn scrolling_hint(text: &str) {
    with_app(|app| {
        if let Some(scrolling) = &mut app.scrolling {
            let before = scrolling.hint.take();
            if !text.is_empty() {
                scrolling.hint = Some(Notice::show(text, before));
            }
        }
    });
}

fn scrolling_news(number: u32, news: scroll::News) {
    let is_current = with_app(|app| {
        let current = app.scrolling.as_ref();
        current.is_some_and(|scrolling| scrolling.number == number)
    });
    if is_current != Some(true) {
        return;
    }
    match news {
        scroll::News::Started => scrolling_started(number),
        scroll::News::Lost => scrolling_hint(scroll::TOO_FAST),
        scroll::News::Found => scrolling_hint(""),
        // The helper ends by itself.
        scroll::News::Full => {}
        scroll::News::Ended(end) => {
            cancel_scrolling();
            match end {
                Ok(Some(picture)) => {
                    recent::keep(&picture);
                    open_editor(None, picture);
                }
                Ok(None) => {}
                Err(reason) => say("The page could not be captured", reason),
            }
        }
    }
}

/// Returns false if no page is being captured. The picture arrives as news.
fn finish_scrolling() -> bool {
    with_app(|app| {
        let Some(scrolling) = &mut app.scrolling else {
            return false;
        };
        scrolling.hint = None;
        scrolling.scroller.finish();
        true
    }) == Some(true)
}

/// Nothing is kept.
fn cancel_scrolling() {
    with_app(|app| {
        if app.scrolling.take().is_some() {
            app.tray.show_scrolling(false);
        }
    });
}

/// Shows for a moment that something is done, unless the user turned that off.
fn tell(text: &str) {
    if settings().confirmations {
        tell_always(text);
    }
}

/// Until a window is off the screen, in milliseconds.
const CLOSING: u64 = 300;

/// Shows what was copied and what can be done with it, next to where it is. Without such a card, a short text
/// says it, and while a recording runs, because the card would be in the video.
fn show_card(what: Option<What>, near: Near, text: &str) {
    if !settings().confirmations {
        return;
    }
    let is_recording = with_app(|app| app.recording.is_some()) == Some(true);
    let can_show = !is_recording && drawing::problem_now().is_none();
    let Some(what) = what.filter(|_| can_show) else {
        return tell(text);
    };
    end_card();
    match link::open("card", HANDLER) {
        Ok(window) => {
            window.send(&ToWindow::Card(Card { what, near }));
            with_app(|app| app.windows.push((window, "card")));
        }
        Err(_) => tell(text),
    }
}

/// Takes the card or the bar away. They would be in the next picture.
fn end_card() -> bool {
    let had_card = end_window("card");
    end_window("record") || had_card
}

fn end_window(kind: &'static str) -> bool {
    let window = with_app(|app| {
        let at = app.windows.iter().position(|(_, one)| *one == kind)?;
        if kind == "record" {
            app.asked = None;
        }
        Some(app.windows.remove(at).0)
    });
    let window = window.flatten();
    if let Some(window) = &window {
        window.end();
    }
    window.is_some()
}

/// Shows it until something else takes its place.
fn show_notice(text: &str) -> Option<u32> {
    with_app(|app| {
        app.timer += 1;
        app.notice = Some(Notice::show(text, app.notice.take()));
        app.timer
    })
}

fn tell_always(text: &str) {
    let timer = show_notice(text);
    after(1200, move || {
        with_app(|app| {
            if Some(app.timer) == timer {
                app.notice = None;
            }
        });
    });
}

impl App {
    fn tell_main(&self, news: &ToWindow) {
        for (window, _) in self.windows.iter().filter(|(_, kind)| *kind == "main") {
            window.send(news);
        }
    }

    fn saved(&mut self, path: PathBuf) {
        // Without this file, only the next start does not know the path.
        let _ = system::write_path(&system::last_saved_file(), &path);
        if self.tools.is_some_and(|tools| tools.list_captures) {
            library::add(path.clone());
            self.tell_main(&ToWindow::Captures);
        }
        if files::is_video(&path) {
            self.last_video = Some(path.clone());
            self.tray.enable_trim(true);
        }
        self.last_saved = Some(path);
        self.tray.enable_last_saved();
    }
}
