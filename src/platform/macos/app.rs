//! The menu bar process: it ties the icon, the shortcut and the capture screen together,
//! and starts the windows.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    process::Command as Process,
    time::{Duration, Instant},
};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{HotKey, Modifiers},
};
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSArray, NSRunLoop, NSRunLoopCommonModes};

use super::{
    capture::{self, Prepared, Shot},
    capture_screen::{CaptureScreen, Options, Outcome},
    clipboard, delegate, dialog, drawing, front_window,
    link::{self, WindowLink},
    log,
    notice::{Notice, announce},
    permission::{self, Permission},
    pin::{self, Pin, Wish},
    recorder::{News, Recorder},
    recording_frame::RecordingFrame,
    requests, system, timing,
    tray::{self, Command, Tray},
};
use crate::core::snap::Place;
use crate::core::{
    card::{Card, Near, What},
    color::{Lines, Picked},
    command,
    document::Color,
    files::{self, Target},
    history::Source,
    last_areas::LastAreas,
    message::{Act, FromWindow, ToWindow},
    picture::Picture,
    reading::Found,
    recording::Recording,
    request::Request,
    ruler::size_text,
    selection::PixelRect,
    settings::{Change, Settings, Switch, Tools},
    shortcut::{Purpose, Shortcut, Then},
    update,
};
use crate::platform::Start;
use crate::platform::{
    awake, history, library, reader, recent, running,
    scroll::{self, Scroller},
    snap, timer, updates,
};

enum Capture {
    Idle,
    /// Seconds left, and which countdown this is, so that a cancelled one does nothing.
    CountingDown(u32, Then, u32),
    /// Waiting for macOS to deliver the picture. The number tells captures apart.
    Taking(u32),
    Selecting(CaptureScreen),
}

/// Milliseconds to wait for a picture. It usually takes 60.
const LONGEST_WAIT: u64 = 5000;

/// A recording that has not ended yet.
struct Running {
    number: u32,
    /// For the bar that shows how long it is.
    near: Near,
    what: Recording,
    recorder: Recorder,
    /// Around the area, while pictures arrive.
    frame: Option<RecordingFrame>,
    /// When the first frame was recorded.
    since: Option<Instant>,
    is_stopped: bool,
    /// The user quit boomrust, which has to wait until the video is saved.
    then_quit: bool,
    /// Why it ended early.
    problem: Option<String>,
}

/// What to record, while the user chooses what the video should have.
struct Asked {
    display: u32,
    area: PixelRect,
    scale: f64,
    /// Around the area, so that the user still sees what was chosen.
    frame: Option<RecordingFrame>,
    near: Near,
    /// The bar goes away now, and would otherwise be in the video.
    is_starting: bool,
}

struct App {
    tray: Tray,
    /// The colors in the menu.
    picked: Picked,
    capture: Capture,
    shortcuts: Shortcuts,
    windows: Vec<(WindowLink, &'static str)>,
    /// An editor that has started but has no picture yet. Starting takes longer than the
    /// user needs to click Edit, so it begins as soon as something is selected.
    next_editor: Option<WindowLink>,
    asked: Option<Asked>,
    recording: Option<Running>,
    scrolling: Option<Scrolling>,
    /// Counts recordings, so that late news about an old one is ignored.
    recordings: u32,
    notice: Option<Notice>,
    pins: Vec<Pin>,
    /// Counts notices, countdowns and captures, so that an old timer does not end a new one.
    timer: u32,
    last_saved: Option<PathBuf>,
    /// The last one of them that is a video.
    last_video: Option<PathBuf>,
    /// The problem with the settings file that the user already knows about.
    known_problem: Option<String>,
    /// What the running capture is for.
    then: Then,
    last_areas: LastAreas,
    /// The tools that boomrust is running for. `None` until it has started.
    tools: Option<Tools>,
    /// Only while a tool needs it.
    prepared: Option<Prepared>,
    /// Messages, as title and text, that wait until no capture is in the way.
    waiting: Vec<(String, String)>,
    /// When the panel at the icon closed last.
    panel_closed: Option<Instant>,
    /// The windows that were open when the main one went away for a moment. Later ones come first.
    resting_for: Option<Vec<u32>>,
    /// Whether the window opens once macOS has said how boomrust was started.
    opens_window: bool,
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
pub fn run(start: Start) {
    let after_restart = matches!(start, Start::AfterRestart);
    let by_hand = matches!(start, Start::ByHand);
    let request = match start {
        Start::For(request) => request,
        _ => None,
    };
    let mtm = main_thread();
    let app = NSApplication::sharedApplication(mtm);
    show_in_dock(false);
    let failed = |reason: &str| dialog::error(mtm, "boomrust could not start", reason);
    let _only_copy = match system::become_only_copy(after_restart) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            // The running copy shows its window, as when it is opened again in Finder.
            let _ = requests::pass_on(&request.unwrap_or(Request::Home));
            return;
        }
        Err(reason) => return failed(&reason),
    };

    let file = system::settings_file();
    let first_run = !file.exists();
    // Without it, everything still works as it comes, and the window would not come back.
    let begun = match first_run {
        true => file.begin(|tool| crate::platform::tool_problem(tool).is_none()),
        false => Ok(()),
    };
    let loaded = file.load();
    delegate::install(
        mtm,
        delegate::Answers {
            started: |at_login| {
                let opens = with_app(|app| std::mem::take(&mut app.opens_window));
                if opens == Some(true) && !at_login {
                    run_soon(|| drop(open_window("main")));
                }
            },
            opened_again: || run_command(Command::Home),
            may_quit: || {
                let may = !stop_recording(true);
                if may {
                    history::quit();
                }
                may
            },
        },
    );
    let tray = match Tray::new(run_command, icon_pressed, |opens| {
        with_app(|app| app.tray.open_menu_on_click(opens));
    }) {
        Ok(tray) => tray,
        Err(reason) => return failed(&reason),
    };
    let last_saved = system::read_path(&system::last_saved_file());
    let last_video = last_saved.clone().filter(|path| files::is_video(path));
    tray.enable_trim(last_video.is_some());
    if last_saved.is_some() {
        tray.enable_last_saved();
    }
    APP.set(Some(App {
        tray,
        picked: Picked::default(),
        capture: Capture::Idle,
        shortcuts: Shortcuts::default(),
        windows: Vec::new(),
        next_editor: None,
        asked: None,
        recording: None,
        scrolling: None,
        recordings: 0,
        notice: None,
        pins: Vec::new(),
        timer: 0,
        last_video,
        last_saved,
        known_problem: None,
        then: Then::Choose,
        last_areas: std::fs::read_to_string(system::last_areas_file())
            .map(|text| LastAreas::parse(&text))
            .unwrap_or_default(),
        tools: None,
        prepared: None,
        waiting: Vec::new(),
        panel_closed: None,
        resting_for: None,
        // macOS says later whether it was the login.
        opens_window: by_hand && !first_run && timing::bench_runs() == 0,
    }));

    use_looks(&loaded.settings);
    awake::start(AWAKE, &loaded.settings);
    timer::start(TIMER);
    history::start(HISTORY);

    let bench = timing::bench_runs() > 0;
    // Dialogs need the event loop, so they wait for it to start.
    run_soon(move || {
        let refused = use_tools(&loaded.settings);
        history::follow(&loaded.settings);
        report_problem(loaded.problem.or(begun.err()));
        // The command line is a convenience, so boomrust works without it too.
        if let Err(reason) = requests::listen(|request| run_soon(move || answer(request))) {
            eprintln!("The command line will not reach boomrust: {reason}");
        }
        if !bench {
            if first_run {
                open_window(FIRST);
            }
            explain_refused(refused);
            if let Some(request) = request {
                answer(request);
            }
            updates::start(UPDATES);
        }
        // macOS may still be finishing it, if boomrust was ended a moment ago.
        after(3000, || {
            // From the first recording on, the file belongs to that.
            // While recording is off, it waits until that is on again.
            let is_first = with_app(|app| app.recordings == 0);
            if is_first == Some(true) && settings().recording {
                save_leftover_recording();
            }
        });
    });
    if bench {
        after(timing::bench_times().0, || {
            bench_capture(timing::bench_runs())
        });
    }
    app.run();
}

pub fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("events arrive on the main thread")
}

fn show_in_dock(on: bool) {
    let policy = if on {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    let app = NSApplication::sharedApplication(main_thread());
    if app.activationPolicy() != policy {
        app.setActivationPolicy(policy);
    }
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
        Ok(()) => tell(
            capture::frame_under_pointer(main_thread()),
            &format!("Copied {text}"),
        ),
        Err(reason) => dialog::error(main_thread(), "The color could not be copied", &reason),
    }
}

fn use_looks(settings: &Settings) {
    log::turn(settings.log);
    show_in_dock(settings.dock_icon);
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
        if !tools.use_screen() {
            app.prepared = None;
        } else if app.prepared.is_none() {
            app.prepared = capture::prepare(main_thread(), move_recording_frame);
        }
        let refused = app.shortcuts.follow(settings);
        let shortcuts = app.shortcuts.active.iter().flatten().count();
        let listeners =
            usize::from(app.shortcuts.manager.is_some()) + usize::from(app.prepared.is_some());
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
    let shows_shortcuts = |kind: &str| kind == "main";
    if with_app(|app| app.windows.iter().any(|(_, kind)| shows_shortcuts(kind))) == Some(false) {
        open_window("main");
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
    use_switches(&settings());
    with_app(|app| {
        for (window, _) in app.windows.iter().filter(|(_, kind)| *kind == "main") {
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
        return say(title, "Turn it on in boomrust's settings.");
    }
    match request {
        // Without options it is like the main shortcut.
        Request::Capture(Then::Choose) => start_capture(),
        Request::Capture(then) => start_capture_for(then),
        Request::Awake(wish) => awake::answer(wish),
        Request::Timer(wish) => timer::answer(wish),
        Request::History => show_history(),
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
        Request::Recent => show_area(Request::Recent),
        Request::Trim(path) => trim(path),
        Request::Edit(path) => {
            if let Some(window) = open_window("file") {
                window.send(&ToWindow::Open(path));
            }
        }
        Request::Open => run_command_now(Command::OpenImage),
        Request::Home => run_command_now(Command::Home),
        Request::Settings => run_command_now(Command::Settings),
    }
}

fn quit() {
    NSApplication::sharedApplication(main_thread()).terminate(None);
}

fn after(milliseconds: u64, work: impl FnOnce() + Send + 'static) {
    let when = DispatchTime::try_from(Duration::from_millis(milliseconds))
        .expect("the delay fits a dispatch time");
    let _ = DispatchQueue::main().after(when, move || run_now(work));
}

/// For threads that have news for the main one.
pub fn on_main_thread(work: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(work);
}

fn run_soon(work: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(move || run_now(work));
}

/// Hands work from the main queue to the run loop. The queue stands still until its current
/// work returns, so a dialog opened from there would hold up every timer and message.
fn run_now(work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            // The queue would clean up temporary objects after each piece of work, but the run
            // loop does so only after the next event, which can take hours.
            autoreleasepool(|_| {
                work();
                show_waiting();
            });
        }
    });
    // SAFETY: the block stays on this thread, which is the main one.
    unsafe {
        let modes = NSArray::from_slice(&[NSRunLoopCommonModes]);
        NSRunLoop::mainRunLoop().performInModes_block(&modes, &block);
    }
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
        dialog::error(main_thread(), &title, &text);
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
    const MENU_FADE: u64 = 200;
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
        Command::History => show_history(),
        Command::ChangeText => show_area(Request::Change),
        Command::Ports => show_area(Request::Ports),
        Command::Rename => show_area(Request::Rename),
        Command::Password => show_area(Request::Password),
        Command::Convert => show_area(Request::Convert),
        Command::Search => show_tool("search"),
        Command::Snippets => show_tool("snippets"),
        Command::Monitor => show_area(Request::Monitor),
        Command::Draw => draw(),
        Command::Recent => show_area(Request::Recent),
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
                    system::show_in_finder(&path);
                } else {
                    dialog::error(
                        main_thread(),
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
            show_area(Request::Settings);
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

#[derive(Default)]
struct Shortcuts {
    /// Listens for keys. Only while there are some to listen for.
    manager: Option<GlobalHotKeyManager>,
    /// One for each `Purpose`.
    active: [Option<HotKey>; Purpose::COUNT],
    /// A new shortcut that waits for the user to press it once, and the window that asked.
    trying: Option<(HotKey, Purpose, WindowLink)>,
    /// The window in which the user is choosing new keys. The shortcut is off until then.
    paused_by: Option<u32>,
}

impl Shortcuts {
    fn listen(&mut self) -> Result<&GlobalHotKeyManager, String> {
        if self.manager.is_none() {
            let manager = GlobalHotKeyManager::new()
                .map_err(|_| "macOS does not let boomrust listen for shortcuts.".to_string())?;
            GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
                if event.state == HotKeyState::Pressed {
                    shortcut_pressed(event.id);
                }
            }));
            self.manager = Some(manager);
        }
        self.manager
            .as_ref()
            .ok_or_else(|| "macOS gave no reason.".into())
    }

    /// Stops listening if there is nothing to listen for.
    fn rest(&mut self) {
        let is_needed = self.active.iter().any(Option::is_some) || self.trying.is_some();
        if !is_needed && self.paused_by.is_none() {
            self.manager = None;
        }
    }

    /// Uses the shortcuts of the tools that are on, and no others. Returns those that do not work,
    /// with the reason. The ones that are in use already stay as they are.
    fn follow(&mut self, settings: &Settings) -> Vec<(Purpose, String)> {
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
                    self.active[purpose as usize] = Some(key);
                    // It starts when the user has chosen the new keys.
                    if self.paused_by.is_some() {
                        self.unregister(key);
                    }
                }
                Err(reason) => refused.push((purpose, reason)),
            }
        }
        self.rest();
        refused
    }

    fn register(&mut self, shortcut: Shortcut) -> Result<HotKey, String> {
        let mut held = Modifiers::empty();
        for (on, modifier) in [
            (shortcut.command, Modifiers::META),
            (shortcut.control, Modifiers::CONTROL),
            (shortcut.option, Modifiers::ALT),
            (shortcut.shift, Modifiers::SHIFT),
        ] {
            held.set(modifier, on);
        }
        let code = shortcut
            .code()
            .parse()
            .map_err(|_| "This key can't be used in a shortcut.".to_string())?;
        let key = HotKey::new(Some(held), code);
        self.listen()?.register(key).map_err(|error| -> String {
            match error {
                global_hotkey::Error::AlreadyRegistered(_) => "Another app already uses it.".into(),
                _ => "macOS did not accept this shortcut.".into(),
            }
        })?;
        Ok(key)
    }

    fn unregister(&self, key: HotKey) {
        if let Some(manager) = &self.manager {
            let _ = manager.unregister(key);
        }
    }

    fn pause(&mut self, window: u32) {
        if self.paused_by.is_none() {
            for active in self.active.into_iter().flatten() {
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
            self.unregister(key);
        }
        self.go_on();
    }

    fn go_on(&mut self) {
        self.start_active();
        self.paused_by = None;
        self.rest();
    }

    fn start_active(&mut self) {
        for active in self.active.into_iter().flatten() {
            if let Ok(manager) = self.listen() {
                let _ = manager.register(active);
            }
        }
    }

    fn try_out(&mut self, purpose: Purpose, shortcut: Shortcut, window: WindowLink) {
        if let Some((key, ..)) = self.trying.take() {
            self.unregister(key);
        }
        self.pause(window.id);
        let key = self.register(shortcut).and_then(|key| {
            let other = Purpose::ALL
                .into_iter()
                .find(|other| *other != purpose && self.active[*other as usize] == Some(key));
            if let Some(other) = other {
                self.unregister(key);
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
            self.start_active();
            self.active[purpose as usize] = Some(key);
            self.paused_by = None;
        }
    }

    fn drop(&mut self, purpose: Purpose) {
        if let Some(key) = self.active[purpose as usize].take()
            && self.paused_by.is_none()
        {
            self.unregister(key);
        }
        self.rest();
    }
}

fn shortcut_pressed(id: u32) {
    let purpose = with_app(|app| {
        if let Some((key, _, window)) = &app.shortcuts.trying
            && key.id() == id
        {
            window.send(&ToWindow::ShortcutArrived);
            return None;
        }
        let active = app.shortcuts.active;
        let has_key =
            |purpose: &Purpose| active[*purpose as usize].is_some_and(|key| key.id() == id);
        Purpose::ALL.into_iter().find(has_key)
    });
    if let Some(Some(purpose)) = purpose {
        run_soon(move || {
            let settings = settings();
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
                        None => show_history(),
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
                start_capture_for(then);
            }
        });
    }
}

/// Moves the window in front.
fn snap(place: Place) {
    if front_window::permission() != Permission::Granted {
        return say(
            "macOS does not let boomrust move windows yet",
            "In boomrust's settings, Snap Windows has a button for that.",
        );
    }
    // Seeing the window move is enough, but nothing happening needs a reason.
    if let Err(reason) = snap::snap(place) {
        tell_always(capture::frame_under_pointer(main_thread()), &reason);
    }
}

// Windows

const HANDLER: link::Handler = link::Handler {
    message: |id, message| run_soon(move || window_message(id, message)),
    pin: |picture| {
        run_soon(move || {
            let (screen, scale) = capture::screen_for_pin(main_thread());
            let frame = pin::in_middle(screen, picture.size(), scale);
            pin_picture(picture, frame);
        });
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
        dialog::error(main_thread(), title, text);
    } else if let (Some(path), Some(window)) = (path, open_window("trim")) {
        window.send(&ToWindow::Open(path));
    }
}

/// The main window for somebody who has never seen it.
const FIRST: &str = "first";

fn open_window(opens: &'static str) -> Option<WindowLink> {
    end_drawing();
    let kind = if opens == FIRST { "main" } else { opens };
    // One of these is enough.
    let only_one = matches!(kind, "main" | "history" | "search" | "snippets");
    let open = with_app(|app| {
        let mut open = app.windows.iter().filter(|_| only_one);
        let window = open.find(|(_, open)| *open == kind);
        window.map(|(window, _)| window.send(&ToWindow::ComeForward))
    });
    if open.flatten().is_some() {
        return None;
    }
    match link::open(opens, HANDLER) {
        Ok(window) => {
            with_app(|app| {
                app.windows.push((window.clone(), kind));
                if kind == "draw" {
                    app.tray.show_drawing(true);
                }
            });
            if kind == "main" {
                window.send(&ToWindow::Update(updates::stage()));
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
            dialog::error(main_thread(), "The window could not be opened", &reason);
            None
        }
    }
}

/// Whether a click on the icon may show the panel. Otherwise it shows the menu, which can stop what is going on
/// and is in no picture for longer than that.
fn may_show_panel() -> bool {
    let is_busy = with_app(|app| {
        !matches!(app.capture, Capture::Idle)
            || app.asked.is_some()
            || app.recording.is_some()
            || app.scrolling.is_some()
            || app.windows.iter().any(|(_, kind)| *kind == "draw")
    });
    is_busy == Some(false) && !dialog::is_open()
}

/// The mouse went down on the icon. Returns whether its menu should open.
fn icon_pressed(place: tray::Place) -> bool {
    if !may_show_panel() {
        return true;
    }
    run_soon(move || show_panel(place));
    false
}

/// Shows the panel next to the icon, or takes it away again.
fn show_panel(rect: tray::Place) {
    // A click on the icon also takes the focus from the panel, which closes it. Then nothing else has to happen.
    const SAME_CLICK: Duration = Duration::from_millis(500);
    let just_closed = with_app(|app| app.panel_closed.is_some_and(|at| at.elapsed() < SAME_CLICK));
    if end_window("panel") || just_closed != Some(false) {
        return;
    }
    let Some(near) = capture::near_icon(main_thread(), rect) else {
        return show_area(Request::Home);
    };
    match link::open("panel", HANDLER) {
        Ok(window) => {
            let copied = history::list(Source::Copied);
            let copies = copied.as_ref().map_or(0, |(_, entries)| entries.len());
            let stage = updates::stage();
            let what = What::Panel(copies, stage.menu_line().is_some());
            window.send(&ToWindow::Card(Card { what, near }));
            window.send(&ToWindow::Update(stage));
            window.send(&running::now());
            if let Some((key, entries)) = copied {
                window.send_history(Source::Copied, key, entries);
            }
            with_app(|app| app.windows.push((window, "panel")));
        }
        Err(reason) => dialog::error(main_thread(), "The window could not be opened", &reason),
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
        Err(reason) => dialog::error(main_thread(), "The editor could not be opened", &reason),
    }
}

// Pinned pictures

fn pin_picture(picture: Picture, frame: objc2_foundation::NSRect) {
    let number = with_app(|app| {
        app.timer += 1;
        app.timer
    })
    .unwrap_or_default();
    log::size("pinned", picture.size());
    let done = |number, wish| run_soon(move || pin_wish(number, wish));
    match Pin::new(main_thread(), number, picture, frame, done) {
        Ok(pin) => {
            with_app(|app| {
                app.pins.push(pin);
                app.tray.enable_close_pins(true);
            });
        }
        Err(reason) => say("The picture could not be pinned", reason),
    }
}

fn pin_wish(number: u32, wish: Wish) {
    if wish == Wish::Close {
        let pin = with_app(|app| {
            let at = app.pins.iter().position(|pin| pin.number == number)?;
            let pin = app.pins.remove(at);
            app.tray.enable_close_pins(!app.pins.is_empty());
            Some(pin)
        });
        drop(pin);
        return;
    }
    let found = with_app(|app| {
        let pin = app.pins.iter().find(|pin| pin.number == number)?;
        Some((pin.picture(), pin.frame()))
    });
    let Some(Some((picture, frame))) = found else {
        return;
    };
    let screen = capture::screen_of(main_thread(), frame);
    let done = picture.and_then(|picture| match wish {
        Wish::Edit => {
            open_editor(None, picture);
            Ok(None)
        }
        Wish::Save => {
            // Another dialog is in the way.
            if dialog::is_open() {
                return Ok(None);
            }
            save(main_thread(), &picture).map(|path| path.map(|path| ("Saved", Some(path))))
        }
        _ => clipboard::copy_picture(&picture).map(|()| Some(("Copied", None))),
    });
    match done {
        Ok(Some((text, path))) => {
            if let Some(path) = &path {
                with_app(|app| app.saved(path.clone()));
            }
            tell(screen, text);
            picture_is_out(path);
        }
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
                let others = app
                    .windows
                    .iter()
                    .filter(|(window, kind)| window.id != id && *kind == "main");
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
            "panel" => app.panel_closed = Some(Instant::now()),
            _ => {}
        }
        // It may have closed while waiting for a key.
        app.shortcuts.resume(id);
        true
    });
    // tools/measure.py ends its windows itself.
    if !well && was_open == Some(true) && timing::bench_runs() == 0 {
        say(
            "A boomrust window stopped unexpectedly",
            "Changes in that window that were not saved are lost.",
        );
    }
}

/// Starts a new copy, which waits until this one has quit.
fn restart() {
    let started = match system::bundle() {
        Some(bundle) => Process::new("/usr/bin/open")
            .arg("-n")
            .arg(bundle)
            .args(["--args", "--after-restart"])
            .spawn(),
        None => std::env::current_exe()
            .and_then(|program| Process::new(program).arg("--after-restart").spawn()),
    };
    match started {
        Ok(_) => quit(),
        Err(error) => dialog::error(
            main_thread(),
            "boomrust could not restart",
            &format!("Quit it and open it again.\n\n{}", files::reason(&error)),
        ),
    }
}

// Updates

/// Shows what was copied before, or the last captures.
fn show_history() {
    let source = Source::Copied;
    if with_app(|app| matches!(app.capture, Capture::Selecting(_))) == Some(true) {
        return;
    }
    if let Some(reason) = history::problem() {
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
            let some = all
                .filter(|(_, kind)| *kind == source.window() || matches!(*kind, "main" | "panel"));
            some.cloned().collect::<Vec<_>>()
        });
        for (window, kind) in open.unwrap_or_default() {
            match history::list(source) {
                Some((key, entries)) => window.send_history(source, key, entries),
                // The tool was turned off, and the main window has heard that already.
                None if matches!(kind, "main" | "panel") => {}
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
        let screen = capture::frame_under_pointer(main_thread());
        tell(screen, text);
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
                || app.windows.iter().any(|(_, kind)| !matches!(*kind, "main" | "panel"))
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
            app.tell_main(&ToWindow::Update(stage.clone()));
        });
    },
    failed: |reason| {
        // The main window shows it itself.
        let is_shown = with_app(|app| app.windows.iter().any(|(_, kind)| *kind == "main"));
        if is_shown != Some(true) {
            say("boomrust could not be updated", reason);
        }
    },
    updated: |version| {
        let text = format!("boomrust is now version {version}");
        after(1000, move || {
            let screen = capture::frame_under_pointer(main_thread());
            tell(screen, &text);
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
    let mtm = main_thread();
    let finished = with_app(|app| {
        let Capture::CountingDown(left, then, current) = app.capture else {
            return None;
        };
        if current != number {
            return None;
        }
        // A notice from before does not take the number away when its time is over.
        app.timer += 1;
        app.notice = None;
        if left == 0 {
            app.capture = Capture::Idle;
            return Some(then);
        }
        let screen = capture::frame_under_pointer(mtm);
        app.notice = Some(Notice::show(mtm, screen, &left.to_string(), 56.0));
        app.capture = Capture::CountingDown(left - 1, then, number);
        after(1000, move || tick(number));
        None
    });
    if let Some(Some(then)) = finished {
        // Give the last number time to leave the screen.
        after(50, move || start_capture_for(then));
    }
}

fn start_capture() {
    start_capture_for(settings().then);
}

fn start_capture_for(then: Then) {
    if end_card() {
        return after(CLOSING, move || start_capture_for(then));
    }
    timing::mark("trigger");
    if !then.only_reads() && (finish_scrolling() || stop_recording(false)) {
        return;
    }
    // A dialog would be in the picture, and under the capture screen.
    if dialog::is_open() {
        return;
    }
    let mtm = main_thread();
    let is_free = with_app(|app| match app.capture {
        Capture::Idle => true,
        Capture::CountingDown(..) => {
            // The shortcut ends a countdown.
            app.capture = Capture::Idle;
            app.notice = None;
            false
        }
        Capture::Taking(_) | Capture::Selecting(_) => false,
    });
    if is_free != Some(true) {
        return;
    }
    if !permission::granted() {
        return explain_permission(mtm);
    }
    timing::mark("permission checked");
    let number = with_app(|app| {
        app.notice = None;
        app.timer += 1;
        app.capture = Capture::Taking(app.timer);
        app.then = then;
        app.timer
    });
    let Some(number) = number else {
        return;
    };
    after(LONGEST_WAIT, move || give_up(number));
    let with_pointer = !then.only_reads() && settings().pointer;
    capture::display_under_pointer(mtm, with_pointer, move |mtm, shot| {
        let shot = Cell::new(Some(shot));
        run_now(move || {
            if let Some(shot) = shot.take() {
                show_capture(mtm, number, shot);
            }
        });
    });
    // Without this, a picture that never arrives would block every later capture.
    after(10_000, move || {
        show_capture(main_thread(), number, Err("macOS did not answer.".into()));
    });
}

fn explain_permission(mtm: MainThreadMarker) {
    if permission::check() == Permission::NeedsRestart {
        let restart_now = dialog::ask(
            mtm,
            "Restart boomrust to use the new permission",
            "macOS lets an app see the screen only after it has started again.",
            "Restart Now",
        );
        if restart_now {
            restart();
        }
        return;
    }
    let open_settings = dialog::ask(
        mtm,
        "boomrust can't see your screen yet",
        "macOS needs your permission before an app can take screenshots. \
         In System Settings, turn on boomrust under Screen & System Audio Recording. \
         Afterwards boomrust has to restart, and offers to do that.\n\n\
         Pictures stay on this Mac.",
        "Open System Settings",
    );
    if open_settings {
        permission::request();
    }
}

/// macOS sometimes never answers. The shortcut must not stay blocked then.
fn give_up(number: u32) {
    let is_waiting = with_app(|app| {
        let is_waiting = matches!(app.capture, Capture::Taking(taking) if taking == number);
        if is_waiting {
            app.capture = Capture::Idle;
        }
        is_waiting
    });
    if is_waiting == Some(true) {
        capture::forget_displays();
        say(
            "The screen could not be captured",
            "macOS did not send a picture. Try again.",
        );
    }
}

fn show_capture(mtm: MainThreadMarker, number: u32, shot: Result<Shot, String>) {
    let is_expected =
        with_app(|app| matches!(app.capture, Capture::Taking(taking) if taking == number));
    if is_expected != Some(true) {
        return;
    }
    if dialog::is_open() {
        // It came up in the meantime, and would be hidden under the capture screen.
        with_app(|app| app.capture = Capture::Idle);
        return;
    }
    match shot {
        Ok(shot) => {
            let settings = settings();
            // They may have been changed by hand.
            use_switches(&settings);
            log::size("captured", shot.pixels());
            let name = shot.display_name();
            let (then, last) =
                with_app(|app| (app.then, app.last_areas.get(&name))).unwrap_or_default();
            let options = Options {
                highlight_windows: settings.highlight_windows,
                magnifier: settings.magnifier,
                icon_buttons: settings.icon_buttons,
                can_record: settings.recording,
                can_scroll: settings.scrolling,
                then,
                colors: settings.copies_colors_as(),
                ruler_scale: settings.ruler_scale(shot.scale),
                // The display may have another size now.
                last: last.filter(|area| area.is_inside(shot.pixels())),
            };
            let screen = CaptureScreen::open(mtm, shot, options, finish);
            timing::mark("window sent");
            with_app(|app| app.capture = Capture::Selecting(screen));
            if timing::bench_runs() > 0 {
                if matches!(timing::bench_outcome(), Outcome::Edit(_)) {
                    finish(mtm, Outcome::Selected);
                }
                after(timing::bench_times().2, || {
                    finish(main_thread(), timing::bench_outcome());
                });
            }
        }
        Err(reason) => {
            with_app(|app| app.capture = Capture::Idle);
            say("The screen could not be captured", reason);
        }
    }
}

/// Called from inside the capture screen's own event handlers, so the work starts once
/// those have returned.
fn finish(_: MainThreadMarker, outcome: Outcome) {
    run_soon(move || match outcome {
        Outcome::Selected => prepare_editor(),
        Outcome::Switched(switch, on) => set_switch(switch, on),
        outcome => finish_now(outcome),
    });
}

fn finish_now(outcome: Outcome) {
    let mtm = main_thread();
    let screen = with_app(
        |app| match std::mem::replace(&mut app.capture, Capture::Idle) {
            Capture::Selecting(screen) => Some(screen),
            other => {
                app.capture = other;
                None
            }
        },
    );
    let Some(Some(screen)) = screen else {
        return;
    };
    screen.hide();
    timing::mark("closed");
    // If it is not needed, dropping it closes its pipe, and that ends it.
    let next_editor = with_app(|app| app.next_editor.take()).flatten();
    let area = match outcome {
        Outcome::Cancel | Outcome::Selected | Outcome::Switched(..) => return,
        Outcome::Color(color) => {
            let name = remember_color(color);
            let frame = screen.shot().frame;
            let near = screen.shot().near(screen.pointed().unwrap_or_default());
            drop((screen, next_editor));
            // Without the tool, there is nothing more to do with it.
            let what = settings()
                .color_picker
                .then(|| What::Color(name.clone(), color));
            return match clipboard::copy_text(&name) {
                Ok(()) => show_card(frame, what, near, &format!("Copied {name}")),
                Err(reason) => dialog::error(mtm, "The color could not be copied", &reason),
            };
        }
        Outcome::Measure(area) => {
            let size = size_text(area, settings().ruler_scale(screen.shot().scale));
            let frame = screen.shot().frame;
            let near = screen.shot().near(area);
            drop((screen, next_editor));
            return match clipboard::copy_text(&size) {
                Ok(()) => {
                    show_card(frame, What::of_size(&size), near, &format!("Copied {size}"));
                }
                Err(reason) => dialog::error(mtm, "The size could not be copied", &reason),
            };
        }
        Outcome::Record(area) => {
            let (display, scale) = (screen.shot().display, screen.shot().scale);
            let near = screen.shot().near(area);
            remember_area(screen.shot(), area);
            drop((screen, next_editor));
            return ask_recording(display, area, scale, near);
        }
        Outcome::Scroll(area) => {
            let (display, scale) = (screen.shot().display, screen.shot().scale);
            remember_area(screen.shot(), area);
            drop((screen, next_editor));
            return start_scrolling(display, area, scale);
        }
        Outcome::Copy(area)
        | Outcome::Save(area)
        | Outcome::CopyAndSave(area)
        | Outcome::Pin(area)
        | Outcome::Text(area)
        | Outcome::Edit(area) => area,
    };
    remember_area(screen.shot(), area);
    log::size("selected", (area.width, area.height));
    let frame = screen.shot().frame;
    let picture = match screen.shot().part(area) {
        Ok(picture) => picture,
        Err(reason) => return dialog::error(mtm, "The picture could not be read", &reason),
    };
    let result = match outcome {
        Outcome::Edit(_) => {
            drop(screen);
            recent::keep(&picture);
            return open_editor(next_editor, picture);
        }
        Outcome::Text(_) => {
            let near = screen.shot().near(area);
            drop((screen, next_editor));
            return copy_text_in(picture, frame, near);
        }
        Outcome::Pin(_) => {
            // It stays where it was on the screen.
            let place = screen.shot().place_of(area);
            drop((screen, next_editor));
            recent::keep(&picture);
            return pin_picture(picture, place);
        }
        Outcome::Copy(_) => clipboard::copy_picture(&picture)
            .map(|()| Some(("Copied", None)))
            .map_err(|reason| ("The picture could not be copied", reason)),
        Outcome::Save(_) => save(mtm, &picture)
            .map(|path| path.map(|path| ("Saved", Some(path))))
            .map_err(|reason| ("The picture could not be saved", reason)),
        // A cancelled dialog does not take the copy back.
        _ => match clipboard::copy_picture(&picture) {
            Ok(()) => save(mtm, &picture)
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
            drop(screen);
            timing::mark("done");
            recent::keep(&picture);
            if let Some(path) = &path {
                with_app(|app| app.saved(path.clone()));
            }
            tell(frame, done);
            return picture_is_out(path);
        }
        // The user changed their mind.
        Ok(None) => {}
        Err((title, reason)) => dialog::error(mtm, title, &reason),
    }
    // This moment can't be captured again, so go back to the selection.
    screen.show_again();
    with_app(|app| app.capture = Capture::Selecting(screen));
    prepare_editor();
}

/// Copies the text or the QR code in the picture.
fn copy_text_in(picture: Picture, screen: objc2_foundation::NSRect, near: Near) {
    if settings().confirmations {
        // It stays until there is an answer.
        let timer = show_notice(screen, "Reading the text…");
        // On a Mac, the first time after an update can take 15 seconds.
        after(3000, move || {
            if with_app(|app| app.timer) == timer {
                show_notice(screen, "Still reading the text…");
            }
        });
    }
    reader::read(picture, move |answer| {
        run_soon(move || text_arrived(screen, near, answer))
    });
}

fn text_arrived(screen: objc2_foundation::NSRect, near: Near, answer: Result<Found, String>) {
    with_app(|app| {
        app.timer += 1;
        app.notice = None;
    });
    match answer {
        Ok(found) => match found.text().map(clipboard::copy_text) {
            Some(Ok(())) => {
                let text = found.says();
                show_card(screen, What::of_text(found), near, &text);
            }
            // Otherwise it would look as if something was copied.
            None => tell_always(screen, &found.says()),
            Some(Err(reason)) => say("The text could not be copied", reason),
        },
        Err(reason) => say("The text could not be read", reason),
    }
}

fn remember_area(shot: &Shot, area: PixelRect) {
    let name = shot.display_name();
    let text = with_app(|app| {
        let is_new = app.last_areas.get(&name) != Some(area);
        app.last_areas.set(&name, area);
        is_new.then(|| app.last_areas.to_text())
    });
    if let Some(Some(text)) = text {
        // The disk can be slow, and forgetting an area is no reason for a message.
        std::thread::spawn(move || files::replace(&system::last_areas_file(), text.as_bytes()));
    }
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
                    Ok(()) => tell(capture::frame_under_pointer(main_thread()), "Link copied"),
                    Err(reason) => say("The link could not be copied", reason),
                }
            }
        }
        Err(reason) => say("Your command did not work", reason),
    }
}

/// Saves to the chosen folder, or asks. `None` means that the user cancelled.
fn save(mtm: MainThreadMarker, picture: &Picture) -> Result<Option<PathBuf>, String> {
    let settings = settings();
    let time = system::local_time();
    let target = match &settings.folder {
        Some(folder) => Target::Folder(folder.clone(), time),
        None => {
            let name = files::name_for(time);
            let folder = settings.last_folder.as_deref();
            let Some(path) = dialog::save_path(mtm, &name, settings.format, folder) else {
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
fn ask_recording(display: u32, area: PixelRect, scale: f64, near: Near) {
    end_card();
    let bar = match drawing::problem_now() {
        None => link::open("record", HANDLER).ok(),
        Some(_) => None,
    };
    let Some(bar) = bar else {
        return start_recording(display, area, scale, near);
    };
    let what = What::Ask(String::new());
    bar.send(&ToWindow::Card(Card { what, near }));
    with_app(|app| {
        app.windows.push((bar, "record"));
        app.asked = Some(Asked {
            display,
            area,
            scale,
            frame: RecordingFrame::show(main_thread(), &Recording::new(display, area, scale)),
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
        asked.frame = None;
    });
    after(CLOSING, || {
        if let Some(asked) = with_app(|app| app.asked.take()).flatten() {
            start_recording(asked.display, asked.area, asked.scale, asked.near);
        }
    });
}

fn start_recording(display: u32, area: PixelRect, scale: f64, near: Near) {
    let path = system::recording_file();
    save_leftover_recording();
    let settings = settings();
    let what = Recording {
        sound: settings.record_sound,
        microphone: settings.record_microphone,
        pointer: settings.record_pointer,
        ..Recording::new(display, area, scale)
    };
    let started = with_app(|app| {
        app.recordings += 1;
        let number = app.recordings;
        app.recording = Some(Running {
            number,
            near,
            recorder: Recorder::start(number, &what, &path, |number, news| {
                run_now(move || recording_news(number, news));
            })?,
            what,
            frame: None,
            since: None,
            is_stopped: false,
            then_quit: false,
            problem: None,
        });
        app.tray.show_recording(Some(0));
        Ok::<_, String>(())
    });
    if let Some(Err(reason)) = started {
        dialog::error(main_thread(), "The recording could not start", &reason);
    }
}

fn recording_news(number: u32, news: News) {
    match news {
        News::Started => {
            with_app(|app| {
                if let Some(running) = &mut app.recording
                    && running.number == number
                {
                    // Not if it was stopped in the meantime.
                    if !running.is_stopped {
                        running.frame = RecordingFrame::show(main_thread(), &running.what);
                    }
                    running.since = Some(Instant::now());
                }
            });
            show_recording_bar(number);
            show_recorded_time(number);
        }
        News::Ended(None) => recording_ended(number),
        News::Ended(problem) => {
            with_app(|app| {
                if let Some(running) = &mut app.recording
                    && running.number == number
                {
                    running.frame = None;
                    running.problem = running.problem.take().or(problem);
                }
            });
            // macOS may still be finishing the file. If so, it says when that is done.
            after(3000, move || recording_ended(number));
        }
    }
}

/// The displays may have another size or place now, or be gone.
fn move_recording_frame() {
    with_app(|app| {
        if let Some(running) = &mut app.recording
            && running.frame.take().is_some()
        {
            running.frame = RecordingFrame::show(main_thread(), &running.what);
        }
    });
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
        running.frame = None;
        running.recorder.stop();
        let number = running.number;
        // In case macOS never says that it is done.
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

fn recording_ended(number: u32) {
    end_window("recording");
    let ended = with_app(|app| {
        let ended = app.recording.take_if(|running| running.number == number);
        if ended.is_some() {
            app.tray.show_recording(None);
        }
        ended
    });
    let Some(Some(running)) = ended else {
        return;
    };
    let mtm = main_thread();
    let path = system::recording_file();
    if is_complete(&path) {
        if let Some(reason) = running.problem {
            close_capture();
            let text = format!("What was recorded until then is fine.\n\n{reason}");
            dialog::error(mtm, "The recording stopped early", &text);
        }
        save_recording(&path);
    } else {
        let reason = running
            .problem
            .unwrap_or_else(|| "macOS gave no reason.".into());
        close_capture();
        let is_empty = std::fs::metadata(&path).map_or(true, |file| file.len() == 0);
        if is_empty {
            dialog::error(mtm, "Nothing was recorded", &reason);
        } else {
            let text =
                format!("boomrust looks for the finished video again when it starts.\n\n{reason}");
            dialog::error(mtm, "macOS has not finished the video", &text);
        }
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

/// The color picker and the ruler can be open while a recording ends. They would cover what boomrust
/// asks then, and get its keys.
fn close_capture() {
    finish_now(Outcome::Cancel);
}

/// Moves a recording to the chosen folder, or asks. It is deleted only if the user says so.
fn save_recording(path: &Path) {
    let mtm = main_thread();
    let name = files::name_for(system::local_time());
    let mut saved = settings()
        .folder
        .map(|folder| files::move_new(path, &folder, &name));
    loop {
        match saved {
            Some(Ok(new)) => {
                tell(capture::frame_under_pointer(mtm), "Saved");
                if settings().sounds {
                    system::play_sound();
                }
                with_app(|app| app.saved(new));
                return;
            }
            Some(Err(reason)) => {
                close_capture();
                dialog::error(mtm, "The recording could not be saved there", &reason);
            }
            None => {}
        }
        close_capture();
        let settings = settings();
        let folder = settings.last_folder.as_deref();
        saved = match dialog::save_video_path(mtm, &name, folder) {
            Some(new) => {
                system::settings_file().remember_choice(&new, &settings);
                Some(files::move_to(path, &new).map(|()| new))
            }
            None => {
                let keep = dialog::choose(
                    mtm,
                    "Delete this recording?",
                    "It is not saved yet.",
                    "Save…",
                    "Delete",
                );
                if !keep {
                    let _ = std::fs::remove_file(path);
                    return;
                }
                None
            }
        };
    }
}

// Scrolling

/// A page that is being captured while the user scrolls in it.
struct Scrolling {
    number: u32,
    scroller: Scroller,
    what: Recording,
    frame: Option<RecordingFrame>,
    hint: Option<Notice>,
    /// Whether hints have no room next to the area.
    is_covered: bool,
}

fn start_scrolling(display: u32, area: PixelRect, scale: f64) {
    let what = Recording::new(display, area, scale);
    let text = scroll::hint(settings().active_shortcut(Purpose::Choose));
    let hint = Notice::beside(main_thread(), &what, &text);
    let is_covered = hint.is_none();
    let started = with_app(|app| {
        app.recordings += 1;
        let number = app.recordings;
        let scroller = Scroller::start(&what.area_line(), is_covered, move |news| {
            run_now(move || scrolling_news(number, news));
        })?;
        app.scrolling = Some(Scrolling {
            number,
            scroller,
            what,
            frame: None,
            hint,
            is_covered,
        });
        app.tray.show_scrolling(true);
        Ok::<_, String>(())
    });
    if let Some(Err(reason)) = started {
        say("The page could not be captured", reason);
    }
}

/// The first picture is there, so nothing new gets into it.
fn scrolling_started(number: u32) {
    let mt = main_thread();
    with_app(|app| {
        if let Some(scrolling) = &mut app.scrolling {
            scrolling.frame = RecordingFrame::show(mt, &scrolling.what);
        }
    });
    // Where it lies on the area, it has to go before the next pictures.
    scrolling_hint("");
    after(scroll::HINT.as_millis() as u64, move || {
        with_app(|app| {
            if let Some(scrolling) = &mut app.scrolling
                && scrolling.number == number
                && scrolling.is_covered
            {
                scrolling.hint = None;
            }
        });
    });
}

/// Shows this, or without a text what to do, as long as there is room for that.
fn scrolling_hint(text: &str) {
    let usual = scroll::hint(settings().active_shortcut(Purpose::Choose));
    let mt = main_thread();
    with_app(|app| {
        let Some(scrolling) = &mut app.scrolling else {
            return;
        };
        let text = if text.is_empty() { &usual } else { text };
        scrolling.hint = None;
        scrolling.hint = Notice::beside(mt, &scrolling.what, text)
            .or_else(|| Notice::on_display(mt, &scrolling.what, text));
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
        scrolling.frame = None;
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
fn tell(screen: objc2_foundation::NSRect, text: &str) {
    if settings().confirmations {
        tell_always(screen, text);
    }
}

/// Until a window is off the screen, in milliseconds.
const CLOSING: u64 = 300;

/// Shows what was copied and what can be done with it, next to where it is. Without such a card, a short text
/// says it, and while a recording runs, because the card would be in the video.
fn show_card(screen: objc2_foundation::NSRect, what: Option<What>, near: Near, text: &str) {
    if !settings().confirmations {
        return;
    }
    let is_recording = with_app(|app| app.recording.is_some()) == Some(true);
    let can_show = !is_recording && drawing::problem_now().is_none();
    let Some(what) = what.filter(|_| can_show) else {
        return tell(screen, text);
    };
    end_card();
    match link::open("card", HANDLER) {
        Ok(window) => {
            announce(main_thread(), text);
            window.send(&ToWindow::Card(Card { what, near }));
            with_app(|app| app.windows.push((window, "card")));
        }
        Err(_) => tell(screen, text),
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
fn show_notice(screen: objc2_foundation::NSRect, text: &str) -> Option<u32> {
    let mtm = main_thread();
    with_app(|app| {
        app.timer += 1;
        app.notice = Some(Notice::show(mtm, screen, text, 20.0));
        app.timer
    })
}

fn tell_always(screen: objc2_foundation::NSRect, text: &str) {
    let timer = show_notice(screen, text);
    after(1200, move || {
        with_app(|app| {
            if Some(app.timer) == timer {
                app.notice = None;
            }
        });
    });
}

impl App {
    /// Also the panel at the icon.
    fn tell_main(&self, news: &ToWindow) {
        let all = self.windows.iter();
        for (window, _) in all.filter(|(_, kind)| matches!(*kind, "main" | "panel")) {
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

/// Each capture schedules the next, because macOS bunches timers that are set far ahead.
fn bench_capture(runs_left: u32) {
    if runs_left > 1 {
        after(timing::bench_times().1, move || {
            bench_capture(runs_left - 1)
        });
    }
    start_capture();
}
