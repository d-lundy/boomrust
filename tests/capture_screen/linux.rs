//! Uses the real program like a person, with a mouse and a keyboard, on a screen that shows a made-up
//! picture. In that picture every pixel has another color, so a wrong one is always noticed.
//!
//! `scripts/desktop-linux.sh` starts a virtual desktop for it. Without a desktop, nothing runs. With
//! `BOOMRUST_SHOTS`, pictures of what the program shows go to that folder.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{OnceLock, mpsc},
    thread::sleep,
    time::{Duration, Instant},
};

use boomrust::{
    core::{
        color::ColorFormat,
        files::{self, Format},
        geometry,
        picture::Picture,
        selection::{PixelRect, PointRect},
        settings::{Change, SettingsFile, Switch},
        shortcut::Keeper,
        snap::is_near,
    },
    platform::{
        APP_ID,
        canvas::Canvas,
        clipboard, clipboard_watch, desktop_keys, drawing, front_window, permission, ports,
        wayland::{self, Wayland},
        x11::{Board, X11},
    },
};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
    CreateWindowAux, EventMask, PropMode, Rectangle, StackMode, WindowClass,
};
use x11rb::{connection::Connection as _, properties::WmSizeHints, wrapper::ConnectionExt as _};

use super::hands::{
    C, CONTROL, DOWN, E, ENTER, ESCAPE, Hands, L, N, P, R, RIGHT, S, SHIFT, TAB, W, X,
};

#[path = "recording.rs"]
mod recording;
#[path = "scrolling.rs"]
mod scrolling;

/// Whether this desktop runs on Wayland. Its X11 support still shows the made-up picture.
fn has_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// GNOME takes only one picture at a time, so looking too often would stop the captures of boomrust.
fn is_slow_to_look() -> bool {
    static IS_SLOW: OnceLock<bool> = OnceLock::new();
    *IS_SLOW.get_or_init(|| has_wayland() && wayland::needs_portal())
}

/// The color of a pixel, which no other one has on screens up to 4096 x 4096.
fn color(x: u32, y: u32) -> [u8; 3] {
    [
        (x & 255) as u8,
        (y & 255) as u8,
        ((x >> 8) << 4 | y >> 8) as u8,
    ]
}

fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        if start.elapsed() > Duration::from_secs(30) {
            keep(&picture_now(), "failed");
            panic!("waited for {what}");
        }
        let pause = if is_slow_to_look() { 500 } else { 30 };
        sleep(Duration::from_millis(pause));
    }
}

fn picture_now() -> Canvas {
    if has_wayland() {
        let mut wayland = Wayland::connect().unwrap();
        let mut shots = wayland::shots(&mut wayland, false).unwrap();
        return shots.remove(0).picture;
    }
    X11::connect().unwrap().capture(false).unwrap().picture
}

fn keep(now: &Canvas, name: &str) {
    if let Some(folder) = std::env::var_os("BOOMRUST_SHOTS") {
        let all = PixelRect::whole(now.size());
        let png = files::encode(&now.part(all).unwrap(), Format::Png, 0).unwrap();
        std::fs::write(Path::new(&folder).join(format!("{name}.png")), png).unwrap();
    }
}

/// A screen with the made-up picture, and hands to use it.
struct Desktop {
    x11: X11,
    hands: RefCell<Hands>,
    board: Board,
    size: (u32, u32),
}

impl Desktop {
    fn new() -> Self {
        let x11 = X11::connect().unwrap();
        // Openbox puts all windows under one of its own, which it places at the bottom as it starts.
        // Whatever goes to the bottom before that would hide them all.
        let name = b"_NET_SUPPORTING_WM_CHECK";
        let atom = x11.connection.intern_atom(false, name).unwrap();
        let atom = atom.reply().unwrap().atom;
        wait_until("the window manager", || {
            let any = AtomEnum::ANY;
            let ask = x11
                .connection
                .get_property(false, x11.screen.root, atom, any, 0, 1);
            has_wayland() || ask.unwrap().reply().unwrap().value_len > 0
        });
        let area = x11.desktop();
        let size = (area.width as u32, area.height as u32);
        let mut board = Board::new(&x11, area, !has_wayland(), EventMask::NO_EVENT).unwrap();
        let frame = board.frame();
        for (pixel, n) in frame.pixels.iter_mut().zip(0..) {
            let [r, g, b] = color(n % size.0, n / size.0);
            *pixel = u32::from_be_bytes([255, r, g, b]);
        }
        let all = frame.area();
        if has_wayland() {
            fill_screen(&x11, board.window);
        }
        hide_pointer(&x11, board.window);
        x11.connection.map_window(board.window).unwrap();
        // Under everything else.
        let below = ConfigureWindowAux::new().stack_mode(StackMode::BELOW);
        x11.connection
            .configure_window(board.window, &below)
            .unwrap();
        x11.finish().unwrap();
        sleep(Duration::from_millis(200));
        board.show(&x11, &[all]).unwrap();
        // The server itself draws it again wherever something was in front of it.
        let (root, connection) = (x11.screen.root, &x11.connection);
        let [copy, context] = [(); 2].map(|()| connection.generate_id().unwrap());
        let (width, height) = (size.0 as u16, size.1 as u16);
        connection
            .create_pixmap(x11.screen.root_depth, copy, root, width, height)
            .unwrap();
        connection
            .create_gc(context, root, &CreateGCAux::new())
            .unwrap();
        connection
            .copy_area(board.window, copy, context, 0, 0, 0, 0, width, height)
            .unwrap();
        let look = ChangeWindowAttributesAux::new().background_pixmap(copy);
        connection
            .change_window_attributes(board.window, &look)
            .unwrap();
        x11.finish().unwrap();
        Self {
            hands: RefCell::new(Hands::new(size)),
            x11,
            board,
            size,
        }
    }

    fn now(&self) -> Canvas {
        picture_now()
    }

    /// Whether the screen shows only the made-up picture.
    fn is_free(&self) -> bool {
        let (width, _) = self.size;
        let now = self.now();
        now.pixels.iter().zip(0..).all(|(pixel, n)| {
            let [_, r, g, b] = pixel.to_be_bytes();
            [r, g, b] == color(n % width, n / width)
        })
    }

    fn keep(&self, name: &str) {
        keep(&self.now(), name);
    }

    fn use_hands(&self, how: impl FnOnce(&mut Hands)) {
        how(&mut self.hands.borrow_mut());
        // As fast as a very quick person.
        sleep(Duration::from_millis(12));
    }

    fn move_to(&self, at: (i16, i16)) {
        self.use_hands(|hands| hands.move_to(at));
    }

    fn press(&self) {
        self.use_hands(|hands| hands.button(true));
    }

    fn release(&self) {
        self.use_hands(|hands| hands.button(false));
    }

    fn click(&self, at: (i16, i16)) {
        self.move_to(at);
        self.press();
        self.release();
    }

    fn drag(&self, from: (i16, i16), to: (i16, i16)) {
        self.move_to(from);
        self.press();
        const STEPS: i16 = 10;
        for step in 1..=STEPS {
            let on_way = |from: i16, to: i16| from + (to - from) / STEPS * step;
            self.move_to((on_way(from.0, to.0), on_way(from.1, to.1)));
        }
        // A hand slows down before it lets go.
        for off in [3, 2, 1, 0] {
            sleep(Duration::from_millis(30));
            self.move_to((to.0 - off, to.1));
        }
        self.release();
    }

    /// Presses the last key while the others are held.
    fn keys(&self, keys: &[u32]) {
        for key in keys {
            self.use_hands(|hands| hands.key(*key, true));
        }
        for key in keys.iter().rev() {
            self.use_hands(|hands| hands.key(*key, false));
        }
    }
}

/// Some desktops draw the pointer into every picture if they have no graphics card.
fn hide_pointer(x11: &X11, window: u32) {
    let connection = &x11.connection;
    let [empty, pointer] = [(); 2].map(|()| connection.generate_id().unwrap());
    connection.create_pixmap(1, empty, window, 1, 1).unwrap();
    let context = connection.generate_id().unwrap();
    let clear = CreateGCAux::new().foreground(0);
    connection.create_gc(context, empty, &clear).unwrap();
    let all = Rectangle {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    connection
        .poly_fill_rectangle(empty, context, &[all])
        .unwrap();
    connection
        .create_cursor(pointer, empty, empty, 0, 0, 0, 0, 0, 0, 0, 0)
        .unwrap();
    let look = ChangeWindowAttributesAux::new().cursor(pointer);
    connection.change_window_attributes(window, &look).unwrap();
}

/// Asks for the whole screen, without a frame and a panel.
fn fill_screen(x11: &X11, window: u32) {
    let connection = &x11.connection;
    let atom = |name: &str| {
        let asked = connection.intern_atom(false, name.as_bytes()).unwrap();
        asked.reply().unwrap().atom
    };
    // KDE shows a full-screen window that is in use above everything, also above pinned pictures.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    // Sway hides new windows behind one that fills the screen. Alone, a window gets all of it anyway.
    if desktop == "sway" {
        return;
    }
    let mut states = vec![atom("_NET_WM_STATE_FULLSCREEN")];
    if desktop == "KDE" {
        states.push(atom("_NET_WM_STATE_BELOW"));
    }
    let name = atom("_NET_WM_STATE");
    connection
        .change_property32(PropMode::REPLACE, window, name, AtomEnum::ATOM, &states)
        .unwrap();
}

/// Checks that `picture` is the part of the made-up picture between these two points.
fn check(picture: &Picture, from: (u32, u32), to: (u32, u32)) {
    // Both ends belong to it.
    assert_eq!(picture.size(), (to.0 - from.0 + 1, to.1 - from.1 + 1));
    let (width, _) = picture.size();
    for (pixel, n) in picture.rgba().as_chunks::<4>().0.iter().zip(0..) {
        let (x, y) = (from.0 + n % width, from.1 + n / width);
        let [r, g, b] = color(x, y);
        assert_eq!(*pixel, [r, g, b, 255], "at {x}, {y}");
    }
}

/// The running program with a folder of its own.
struct Program {
    child: Child,
    folder: tempfile::TempDir,
}

/// Names a script that this desktop runs when Ctrl+Shift+X is pressed.
const SHORTCUT: &str = "BOOMRUST_SHORTCUT";
/// The installed program with `BOOMRUST_PROGRAM`, and else the one built with the test.
fn program() -> String {
    std::env::var("BOOMRUST_PROGRAM").unwrap_or(env!("CARGO_BIN_EXE_boomrust").into())
}

fn is_installed() -> bool {
    std::env::var_os("BOOMRUST_PROGRAM").is_some()
}

impl Program {
    fn start() -> Self {
        Self::start_in(&std::env::temp_dir())
    }

    fn start_in(folder: &Path) -> Self {
        let folder = tempfile::tempdir_in(folder).unwrap();
        let pictures = folder.path().join("pictures");
        std::fs::create_dir(&pictures).unwrap();
        let settings = SettingsFile::new(folder.path().join("settings.toml"));
        settings.create().unwrap();
        settings.save(&Change::Folder(Some(pictures))).unwrap();
        // They would be in front of the made-up picture.
        let quiet = Change::Switch(Switch::Confirmations, false);
        settings.save(&quiet).unwrap();
        for tool in Switch::TOOLS {
            settings.save(&Change::Switch(tool, true)).unwrap();
        }
        if let Some(shortcut) = std::env::var_os(SHORTCUT) {
            let data = folder.path().display();
            let text = format!("BOOMRUST_DATA='{data}' exec '{}' capture\n", program());
            std::fs::write(shortcut, text).unwrap();
        }
        Self {
            child: Self::spawn(folder.path()),
            folder,
        }
    }

    /// As a new user has it, without settings.
    fn start_for_the_first_time() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self {
            child: Self::spawn(folder.path()),
            folder,
        }
    }

    fn spawn(folder: &Path) -> Child {
        let mut command = Command::new(program());
        command.env("BOOMRUST_DATA", folder);
        command.env("BOOMRUST_TIMING", "1").spawn().unwrap()
    }

    fn run(&self, arguments: &[&str]) {
        let status = Command::new(program())
            .args(arguments)
            .env("BOOMRUST_DATA", self.folder.path())
            .status();
        assert!(status.unwrap().success());
    }

    fn saved(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(self.folder.path().join("pictures")).unwrap();
        files.map(|file| file.unwrap().path()).collect()
    }

    /// The processes it has started, with their arguments.
    fn helpers(&self) -> Vec<(u32, String)> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir("/proc").unwrap().flatten() {
            let Ok(id) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let read = |name| std::fs::read_to_string(entry.path().join(name)).unwrap_or_default();
            let parent = format!("PPid:\t{}\n", self.child.id());
            if read("status").contains(&parent) {
                found.push((id, read("cmdline").replace('\0', " ").trim().to_owned()));
            }
        }
        found
    }

    fn helper(&self, argument: &str) -> Option<u32> {
        let helpers = self.helpers().into_iter();
        let mut fitting = helpers.filter(|(_, line)| line.contains(argument));
        fitting.next().map(|(id, _)| id)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Memory in KB: what belongs to this process alone, and with its share of the rest.
fn memory(id: u32) -> (u64, u64) {
    let text = std::fs::read_to_string(format!("/proc/{id}/smaps_rollup")).unwrap();
    let sum = |names: &[&str]| {
        let lines = text.lines();
        let fitting = lines.filter(|line| names.iter().any(|name| line.starts_with(name)));
        fitting
            .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
            .sum()
    };
    (sum(&["Private_Clean:", "Private_Dirty:"]), sum(&["Pss:"]))
}

fn tell_memory(name: &str, id: u32) {
    let (own, shared) = memory(id);
    println!("memory: {name}: {own} KB of its own, {shared} KB with its share");
}

fn has_shortcut() -> bool {
    match desktop_keys::keeper() {
        Keeper::Boomrust => true,
        // It knows only installed programs.
        Keeper::Desktop => is_installed(),
        Keeper::User => std::env::var_os(SHORTCUT).is_some(),
    }
}

/// Presses the shortcut, or uses the command where there is none.
fn begin_capture(desktop: &Desktop, program: &Program) {
    if has_shortcut() {
        desktop.keys(&[CONTROL, SHIFT, X]);
    } else {
        program.run(&["capture"]);
    }
}

/// Starts a capture and waits for the capture screen.
fn start_capture(desktop: &Desktop, program: &Program) {
    begin_capture(desktop, program);
    if is_slow_to_look() {
        sleep(Duration::from_millis(1500));
    }
    wait_until("the capture screen", || !desktop.is_free());
}

/// Says yes to a question of the desktop.
fn click_blue(desktop: &Desktop) {
    // The button that says yes is the highest thing in GNOME's blue.
    let now = desktop.now();
    let is_blue = |pixel: &u32| pixel & 0x00ff_ffff == 0x0035_84e4;
    let first = now.pixels.iter().position(is_blue).expect("a blue button");
    let edge = now.pixels[first..].iter().take_while(|p| is_blue(p));
    let (width, first) = (desktop.size.0 as usize, first + edge.count() / 2);
    desktop.click(((first % width) as i16, (first / width) as i16 + 14));
}

/// The desktop asks the user whether boomrust may have its shortcuts.
fn allow_shortcuts(desktop: &Desktop, program: &Program, name: &str) {
    if desktop_keys::keeper() != Keeper::Desktop || !is_installed() {
        return;
    }
    wait_until("the question of the desktop", || !desktop.is_free());
    sleep(Duration::from_secs(2));
    let window = program.helper("--window");
    assert_eq!(window, None, "a window would hide the question");
    desktop.keep(name);
    if recording::is_kde() {
        desktop.click((743, 656));
    } else {
        click_blue(desktop);
    }
    desktop.move_to((60, 700));
    wait_until("the end of the question", || desktop.is_free());
    println!("ok: the desktop asks for its shortcuts, and gets a yes");
}

/// A new user sees the question of the desktop first, if there is one, and then the first window.
fn first_start(desktop: &Desktop) {
    let program = Program::start_for_the_first_time();
    allow_shortcuts(desktop, &program, "0-question");
    see_welcome(desktop, &program, "0-welcome");
    drop(program);
    println!("ok: the first window opens, and hides no question");
    if permission::is_needed() && is_installed() {
        // The test needs the permission too, to see anything.
        permit(false);
        let program = Program::start_for_the_first_time();
        wait_until_helper(&program);
        sleep(Duration::from_secs(3));
        permit(true);
        see_welcome(desktop, &program, "0-permission");
        println!("ok: the first window asks for the permission");
    }
}

fn wait_until_helper(program: &Program) {
    let start = Instant::now();
    while program.helper("--window welcome").is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "no window");
        sleep(Duration::from_millis(200));
    }
}

fn see_welcome(desktop: &Desktop, program: &Program, name: &str) {
    wait_until_helper(program);
    wait_until("the first window", || has_window(desktop));
    sleep(Duration::from_secs(3));
    desktop.keep(name);
    if name == "0-welcome" {
        let below = below_the_last_button(&desktop.now());
        assert!((20..=30).contains(&below), "{below} px below the button");
    }
    desktop.keys(&[CONTROL, W]);
    wait_until("the first window to close", || {
        program.helper("--window welcome").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
}

/// How much of the window is empty below its lowest blue, which is the button at its end.
fn below_the_last_button(now: &Canvas) -> usize {
    let width = now.size().0 as usize;
    let is = |pixel: &u32, color| pixel & 0xff_ff_ff == color;
    let last = now.pixels.iter().rposition(|pixel| is(pixel, 0x25_63_eb));
    let below = now.pixels[last.expect("no button")..].iter().step_by(width);
    below
        .skip(1)
        .take_while(|pixel| is(pixel, 0xff_ff_ff))
        .count()
}

/// Writes into the desktop's list whether boomrust may capture.
fn permit(yes: bool) {
    const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
    let method = if yes {
        "SetPermission"
    } else {
        "DeletePermission"
    };
    let mut call = Command::new("gdbus");
    call.args(["call", "--session", "--dest", STORE])
        .args([
            "--object-path",
            "/org/freedesktop/impl/portal/PermissionStore",
        ])
        .args(["--method", &format!("{STORE}.{method}"), "screenshot"]);
    match yes {
        true => call.args(["true", "screenshot", APP_ID, "['yes']"]),
        false => call.args(["screenshot", APP_ID]),
    };
    assert!(call.status().unwrap().success());
}

fn capture_and_copy(desktop: &Desktop, program: &Program) {
    // The program needs a moment until it has the shortcut.
    wait_until("the program", || {
        program.folder.path().join("requests").exists()
    });
    sleep(Duration::from_millis(500));
    // After the first start, no desktop asks again.
    sleep(Duration::from_secs(2));
    tell_memory("tray", program.child.id());
    start_capture(desktop, program);
    desktop.move_to((400, 300));
    sleep(Duration::from_millis(100));
    desktop.keep("1-capture-screen");
    desktop.drag((100, 120), (420, 330));
    sleep(Duration::from_millis(100));
    desktop.keep("2-selection");
    if let Some(id) = program.helper("--select") {
        tell_memory("capture screen", id);
    }
    desktop.keys(&[ENTER]);
    wait_until("the end of the capture", || desktop.is_free());
    check(&copied(), (100, 120), (420, 330));
    let how = match (desktop_keys::keeper(), has_shortcut()) {
        (Keeper::Boomrust, _) => "its own shortcut",
        (Keeper::Desktop, true) => "the shortcut that the desktop allowed",
        (_, true) => "a shortcut set in the desktop",
        (_, false) => "the command, without a shortcut,",
    };
    println!("ok: {how} captures and Enter copies every pixel");
    wait_until("the process of the capture screen to end", || {
        program.helper("--select").is_none()
    });

    start_capture(desktop, program);
    desktop.keys(&[ESCAPE]);
    wait_until("the end of the capture", || desktop.is_free());
    check(&copied(), (100, 120), (420, 330));
    println!("ok: Esc ends a capture and leaves the clipboard alone");
}

fn copied() -> Picture {
    let mut last = Err(String::new());
    wait_until("a picture on the clipboard", || {
        last = clipboard::picture();
        last.is_ok()
    });
    last.unwrap()
}

fn save(desktop: &Desktop, program: &Program) {
    start_capture(desktop, program);
    let (width, height) = desktop.size;
    let end = (width as i16 - 1, height as i16 - 1);
    desktop.drag((30, 40), end);
    desktop.keys(&[CONTROL, S]);
    wait_until("the end of the capture", || desktop.is_free());
    wait_until("the file", || program.saved().len() == 1);
    let bytes = std::fs::read(&program.saved()[0]).unwrap();
    let picture = files::decode(&bytes).unwrap();
    check(&picture, (30, 40), (width - 1, height - 1));
    // The main window shows it from this list.
    let list = program.folder.path().join("saved-files.txt");
    let name = program.saved()[0].file_name().unwrap().to_owned();
    wait_until("the list of captures", || {
        let list = std::fs::read_to_string(&list).unwrap_or_default();
        list.lines().count() == 1 && list.contains(name.to_str().unwrap())
    });
    println!("ok: Ctrl+S saves every pixel, up to the corner of the screen");
}

/// The command line, for desktops where boomrust cannot have a shortcut of its own.
/// Finds the last capture again, opens it in the editor, and lets boomrust forget it.
fn recent_captures(desktop: &Desktop, program: &Program) {
    let kept = program.folder.path().join("recent");
    let is_kept = |count| super::tools::kept_pictures(&kept) == Some(count);
    assert!(!kept.exists(), "nothing is kept unless the user wants it");
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    let set = |on| {
        file.save(&Change::Switch(Switch::RecentCaptures, on))
            .unwrap();
    };
    set(true);
    // The settings are read before each capture.
    for (count, end) in [(1, (420, 330)), (2, (300, 250))] {
        start_capture(desktop, program);
        desktop.drag((100, 120), end);
        sleep(Duration::from_millis(100));
        desktop.keys(&[ENTER]);
        wait_until("the end of the capture", || desktop.is_free());
        wait_until("the capture to be kept", || is_kept(count));
    }
    super::tools::check_encrypted(&kept);
    let open = || {
        program.run(&["recent"]);
        wait_until("the window", || {
            program.helper("--window recent").is_some() && has_window(desktop)
        });
        sleep(Duration::from_secs(3));
    };
    let gone = |window| {
        wait_until("the window to close", || program.helper(window).is_none());
        wait_until("the end of the window", || desktop.is_free());
    };
    open();
    desktop.keep("5-recent");
    desktop.keys(&[DOWN]);
    desktop.keys(&[ENTER]);
    gone("--window recent");
    wait_until("the older capture", || copied().size() == (321, 211));
    check(&copied(), (100, 120), (420, 330));
    open();
    desktop.keys(&[CONTROL, E]);
    wait_until("the editor", || {
        program.helper("--window edit-recent").is_some()
            && program.helper("--window recent").is_none()
            && has_window(desktop)
    });
    sleep(Duration::from_secs(6));
    desktop.keep("5-recent-editor");
    desktop.keys(&[CONTROL, C]);
    wait_until("the copy from the editor", || copied().size() == (201, 131));
    check(&copied(), (100, 120), (300, 250));
    desktop.keys(&[CONTROL, W]);
    gone("--window edit-recent");
    set(false);
    program.run(&["capture"]);
    // Looking too early would disturb the capture on some desktops.
    if is_slow_to_look() {
        sleep(Duration::from_millis(1500));
    }
    wait_until("everything to be forgotten", || !kept.exists());
    wait_until("the capture screen", || !desktop.is_free());
    desktop.keys(&[ESCAPE]);
    wait_until("the end of the capture", || desktop.is_free());
    println!(
        "ok: a recent capture is copied and edited again, and forgotten when that is turned off"
    );
}

fn command_line(desktop: &Desktop, program: &Program) {
    program.run(&["capture", "--copy"]);
    if is_slow_to_look() {
        sleep(Duration::from_millis(1500));
    }
    wait_until("the capture screen", || !desktop.is_free());
    desktop.drag((200, 210), (250, 260));
    wait_until("the end of the capture", || desktop.is_free());
    wait_until("the new copy", || copied().size() == (51, 51));
    check(&copied(), (200, 210), (250, 260));
    println!("ok: a command captures and copies at once");
}

/// Turns the color picker on, and picks a color with a click and one with the keyboard.
fn pick_colors(desktop: &Desktop, program: &Program) {
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    file.save(&Change::ColorFormat(ColorFormat::Rgb)).unwrap();
    let at = (200, 210);
    for by_key in [false, true] {
        program.run(&["color"]);
        if is_slow_to_look() {
            sleep(Duration::from_millis(1500));
        }
        wait_until("the capture screen", || !desktop.is_free());
        desktop.move_to(at);
        sleep(Duration::from_millis(500));
        let (x, y) = (at.0 as u32, at.1 as u32);
        let wanted = if by_key {
            desktop.keys(&[RIGHT]);
            desktop.keys(&[ENTER]);
            color(x + 1, y)
        } else {
            // Some desktops draw the pointer into every picture, so this looks next to it. There the
            // screen is not darker, and the pixel is in the middle of the magnifier.
            wait_until("the pixel in the magnifier", || {
                let now = desktop.now();
                let (beside, large) = (now.color(x - 20, y - 20), now.color(x + 80, y + 80));
                beside == Some(color(x - 20, y - 20)) && large == Some(color(x, y))
            });
            desktop.keep("1-color");
            desktop.click(at);
            color(x, y)
        };
        wait_until("the end of the capture", || desktop.is_free());
        let wanted = Some(ColorFormat::Rgb.write(wanted));
        wait_until("the color", || clipboard::text() == wanted);
    }
    println!("ok: a click copies the color of the pixel, and so does Enter");
}

/// Measures the screen with a click and with a drag.
fn ruler(desktop: &Desktop, program: &Program) {
    for by_drag in [false, true] {
        program.run(&["measure"]);
        if is_slow_to_look() {
            sleep(Duration::from_millis(1500));
        }
        wait_until("the capture screen", || !desktop.is_free());
        let wanted = if by_drag {
            desktop.drag((100, 120), (420, 330));
            "321 × 211"
        } else {
            desktop.move_to((200, 210));
            sleep(Duration::from_millis(500));
            desktop.keep("1-ruler");
            desktop.click((200, 210));
            // Each pixel differs by 1 from the next one, and 24 count as another color.
            "47 × 47"
        };
        wait_until("the end of the capture", || desktop.is_free());
        wait_until("the size", || clipboard::text().as_deref() == Some(wanted));
    }
    println!("ok: a click copies how much room is around the pixel, and a drag its size");
}

/// The card after measuring is next to the place, goes away for a capture and is not in it.
fn card(desktop: &Desktop, program: &Program) {
    if has_wayland() && !wayland::has_layers() {
        return;
    }
    let _compositor = Compositor::start();
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    let show = |on| {
        file.save(&Change::Switch(Switch::Confirmations, on))
            .unwrap();
    };
    // The settings are read before each capture.
    show(true);
    program.run(&["measure"]);
    wait_until("the capture screen", || !desktop.is_free());
    desktop.drag((100, 120), (420, 330));
    wait_until("the card", || program.helper("--window card").is_some());
    let is_covered = || {
        let now = desktop.now();
        now.color(260, 400) != Some(color(260, 400))
    };
    wait_until("the card on the screen", is_covered);
    sleep(Duration::from_secs(1));
    desktop.keep("1-card");
    show(false);
    // What was measured can still be seen.
    assert_eq!(desktop.now().color(260, 200), Some(color(260, 200)));
    program.run(&["capture", "--copy"]);
    wait_until("the card to go", || {
        program.helper("--window card").is_none()
    });
    wait_until("the capture screen", || {
        program.helper("--select").is_some()
    });
    sleep(Duration::from_secs(1));
    desktop.drag((150, 340), (400, 440));
    wait_until("the end of the capture", || desktop.is_free());
    wait_until("the copy", || copied().size() == (251, 101));
    check(&copied(), (150, 340), (400, 440));
    println!("ok: the card is next to what was measured, and not in the next picture");
}

/// Copies the text of a window that is really on the screen.
fn copy_text(desktop: &Desktop, program: &Program) {
    program.run(&["settings"]);
    wait_until("the settings", || has_window(desktop));
    sleep(Duration::from_secs(4));
    program.run(&["text"]);
    wait_until("the capture screen", || {
        program.helper("--select").is_some()
    });
    sleep(Duration::from_secs(2));
    let (width, height) = desktop.size;
    desktop.drag((20, 40), (width as i16 - 20, height as i16 - 20));
    // The first tool in the list. What is below the list can be out of sight.
    wait_until("the text", || {
        clipboard::text().is_some_and(|text| text.contains("Sort lines"))
    });
    wait_until("the end of the process that reads", || {
        program.helper("--read").is_none()
    });
    desktop.keys(&[CONTROL, W]);
    wait_until("the settings to close", || {
        program.helper("--window settings").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
    println!("ok: the text of a window is copied");
}

fn pin(desktop: &Desktop, program: &Program) {
    start_capture(desktop, program);
    desktop.drag((100, 100), (299, 249));
    desktop.keys(&[CONTROL, P]);
    wait_until("the pinned picture", || program.helper("--pin").is_some());
    let shows = |x: u32, y: u32, wanted: (u32, u32)| {
        let now = desktop.now();
        now.color(x, y) == Some(color(wanted.0, wanted.1))
    };
    // It is where it was, with a thin edge.
    wait_until("the edge of the pinned picture", || {
        desktop.now().color(100, 180) == Some([128; 3])
    });
    assert!(shows(150, 180, (150, 180)));
    desktop.keep("3-pinned");
    if let Some(id) = program.helper("--pin") {
        tell_memory("pinned picture", id);
    }
    // Often, because on Sway it stopped beside the mouse only now and then.
    for turn in 0..15 {
        let (from, to, now) = match turn % 2 {
            0 => ((150, 200), (450, 300), (450, 280)),
            _ => ((450, 300), (150, 200), (150, 180)),
        };
        desktop.drag(from, to);
        // A hand rests longer than this. Sway can correct the place only while the mouse is still there.
        sleep(Duration::from_millis(250));
        desktop.move_to((60, 700));
        wait_until("the moved picture", || shows(now.0, now.1, (150, 180)));
        // Two quick clicks would open the editor.
        sleep(Duration::from_millis(500));
    }
    assert!(shows(150, 180, (150, 180)), "the old place is free");
    desktop.keep("4-moved");
    println!("ok: a pinned picture stays, and moves with the mouse");
    // Its button is in the top right corner.
    desktop.click((400 + 199 - 20, 220));
    wait_until("the pinned picture to go", || {
        program.helper("--pin").is_none()
    });
    desktop.move_to((60, 700));
    wait_until("the free screen", || desktop.is_free());
    println!("ok: its button closes it");
}

/// Whether much of the screen has a single color, as boomrust's windows have and the made-up picture
/// has not.
fn has_window(desktop: &Desktop) -> bool {
    let now = desktop.now();
    let mut count = std::collections::HashMap::new();
    let some = now.pixels.iter().step_by(97);
    some.for_each(|pixel| *count.entry(pixel).or_insert(0) += 1);
    // The window for videos is mostly pictures. The made-up picture has every color only once.
    count.values().max().unwrap_or(&0) * 97 * 10 > now.pixels.len()
}

/// Whether a color from the middle of the selection is somewhere else than on the made-up picture.
fn shows_picture(desktop: &Desktop) -> bool {
    let wanted = color(250, 200);
    let now = desktop.now();
    now.pixels.iter().zip(0..).any(|(pixel, n)| {
        let [_, r, g, b] = pixel.to_be_bytes();
        // The graphics card can round.
        let is_near = wanted
            .iter()
            .zip([r, g, b])
            .all(|(a, b)| a.abs_diff(b) <= 2);
        is_near && [r, g, b] != color(n % desktop.size.0, n / desktop.size.0)
    })
}

fn windows(desktop: &Desktop, program: &Program) {
    start_capture(desktop, program);
    desktop.drag((100, 100), (399, 299));
    let start = Instant::now();
    desktop.keys(&[CONTROL, E]);
    wait_until("the editor with its picture", || {
        has_window(desktop) && shows_picture(desktop)
    });
    let time = start.elapsed().as_millis();
    if !is_slow_to_look() {
        println!("time: editor after {time} ms, drawn without a graphics card");
    }
    // The first frame can take long, because the runners draw without a graphics card.
    sleep(Duration::from_secs(6));
    desktop.keep("5-editor");
    let id = program.helper("--window editor").expect("the editor runs");
    tell_memory("editor", id);
    desktop.keys(&[CONTROL, C]);
    wait_until("the copy from the editor", || copied().size() == (300, 200));
    check(&copied(), (100, 100), (399, 299));
    println!("ok: the editor opens and copies every pixel");
    // With a new drawing, it asks. Its window is in the middle.
    let (x, y) = (desktop.size.0 as i16 / 2, desktop.size.1 as i16 / 2);
    desktop.drag((x - 60, y - 40), (x + 60, y + 40));
    desktop.keys(&[CONTROL, W]);
    sleep(Duration::from_secs(3));
    desktop.keep("5-unsaved");
    assert!(
        program.helper("--window editor").is_some(),
        "it asks before it closes"
    );
    desktop.keys(&[TAB]);
    desktop.keys(&[TAB]);
    desktop.keys(&[ENTER]);
    wait_until("the editor to close", || {
        program.helper("--window editor").is_none()
    });

    // Starting it again shows the window of the one that runs.
    program.run(&[]);
    wait_until("the main window", || {
        program.helper("--window main").is_some()
    });
    wait_until("it to be seen", || has_window(desktop));
    sleep(Duration::from_secs(4));
    desktop.keep("6-main");
    tell_memory("main", program.helper("--window main").unwrap());
    close_main(desktop, program);
    println!("ok: a second start shows the window of the first");
}

fn close_main(desktop: &Desktop, program: &Program) {
    desktop.keys(&[CONTROL, W]);
    wait_until("the main window to close", || {
        program.helper("--window main").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
}

/// From the moment the last key goes down, or the command starts. Looks again and again without a
/// pause, so the time is too long by one look at most.
fn time_until_shown(desktop: &Desktop, program: &Program) -> Duration {
    let is_pressed = has_shortcut();
    if is_pressed {
        desktop.use_hands(|hands| hands.key(CONTROL, true));
        desktop.use_hands(|hands| hands.key(SHIFT, true));
    }
    let start = Instant::now();
    if is_pressed {
        desktop.hands.borrow_mut().key(X, true);
    } else {
        program.run(&["capture"]);
    }
    let mut looks: Vec<(Duration, Vec<u32>)> = Vec::new();
    let mut changed = None;
    while changed.is_none_or(|at| start.elapsed() < at + Duration::from_millis(300)) {
        assert!(start.elapsed() < Duration::from_secs(30), "no capture");
        let some = desktop.now().pixels.into_iter().step_by(97).collect();
        let time = start.elapsed();
        if looks.first().is_some_and(|(_, before)| *before != some) {
            changed.get_or_insert(time);
        }
        looks.push((time, some));
    }
    // An empty window would be a change too. Only what stays counts.
    let last = &looks.last().unwrap().1;
    let is_whole = |(_, some): &(Duration, Vec<u32>)| {
        some.iter().zip(last).filter(|(a, b)| a == b).count() * 100 > last.len() * 95
    };
    let first = looks.iter().position(is_whole).unwrap();
    // Else this would only be the time of the first look.
    assert!(first > 0, "it was there before the first look");
    let time = looks[first].0;
    let empty = looks[1..first].iter().filter(|look| look.1 != looks[0].1);
    println!(
        "time: whole after {} ms, {} looks at something else before",
        time.as_millis(),
        empty.count()
    );
    if is_pressed {
        for key in [X, SHIFT, CONTROL] {
            desktop.use_hands(|hands| hands.key(key, false));
        }
    }
    time
}

/// What `docs/measurements.md` lists, apart from sizes.
fn measure(desktop: &Desktop, program: &Program) {
    const CAPTURES: usize = 15;
    if is_slow_to_look() {
        println!("not measured: this desktop cannot be watched while boomrust captures");
        return;
    }
    let tray = program.child.id();
    let mut times = Vec::new();
    for _ in 0..CAPTURES {
        times.push(time_until_shown(desktop, program).as_millis());
        desktop.keys(&[ESCAPE]);
        wait_until("the end of the capture", || desktop.is_free());
        wait_until("the process of the capture screen to end", || {
            program.helper("--select").is_none()
        });
        sleep(Duration::from_millis(200));
    }
    times.sort_unstable();
    let (median, worst) = (times[CAPTURES / 2], times[CAPTURES - 1]);
    println!("time: {CAPTURES} capture screens: median {median} ms, worst {worst} ms");
    let looks = Instant::now();
    desktop.is_free();
    println!(
        "time: looking takes up to {} ms of that",
        looks.elapsed().as_millis()
    );
    tell_memory("tray after these captures", tray);
    let used = || {
        let text = std::fs::read_to_string(format!("/proc/{tray}/stat")).unwrap();
        // The name can have spaces, and ends with a bracket.
        let numbers = text.rsplit_once(')').unwrap().1.split_whitespace();
        let ticks = numbers.skip(11).take(2);
        ticks
            .map(|ticks| ticks.parse::<u64>().unwrap())
            .sum::<u64>()
    };
    let before = used();
    sleep(Duration::from_secs(15));
    println!(
        "time: {} ms of processor time in 15 s of rest",
        (used() - before) * 10
    );
}

/// Turns all tools off and on again while it runs. In between, no key does anything.
fn tools_off(desktop: &Desktop, program: &Program) {
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    let threads = || {
        let tasks = std::fs::read_dir(format!("/proc/{}/task", program.child.id()));
        tasks.unwrap().count()
    };
    let turn = |on: bool| {
        for tool in Switch::TOOLS {
            file.save(&Change::Switch(tool, on)).unwrap();
        }
        // It reads them before it answers.
        program.run(&["settings"]);
        wait_until("the window with the tools", || has_window(desktop));
        sleep(Duration::from_secs(4));
        desktop.keep(if on { "8-tools-on" } else { "8-tools-off" });
        desktop.keys(&[CONTROL, W]);
        wait_until("the settings to close", || {
            program.helper("--window settings").is_none()
        });
        wait_until("the end of the window", || desktop.is_free());
        sleep(Duration::from_secs(2));
    };
    let before = threads();
    turn(false);
    let off = threads();
    println!("  {before} threads with all tools, {off} without");
    if desktop_keys::keeper() == Keeper::Desktop && is_installed() {
        assert!(off < before, "something still listens");
    }
    if has_shortcut() && std::env::var_os(SHORTCUT).is_none() {
        desktop.keys(&[CONTROL, SHIFT, X]);
        sleep(Duration::from_secs(3));
        assert!(desktop.is_free(), "a tool that is off has no shortcut");
    }
    turn(true);
    start_capture(desktop, program);
    desktop.keys(&[ESCAPE]);
    wait_until("the end of the capture", || desktop.is_free());
    println!("ok: with all tools off no key does anything, and turned on they work at once");
}

/// Stands in for the panel of a desktop, which shows icons and their menus.
mod panel {
    use super::*;
    use std::collections::HashMap;
    use zbus::{OwnedVariant, interface};

    pub struct Watcher(pub mpsc::Sender<String>);

    #[interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        fn register_status_notifier_item(&self, name: String) {
            let _ = self.0.send(name);
        }

        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            true
        }
    }

    pub const NAME: &str = "org.kde.StatusNotifierWatcher";

    /// A line with its number, its look and the lines inside it.
    pub type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);
}

/// Stands in for the services of a desktop that keep the computer awake.
mod services {
    use std::sync::{Arc, Mutex};
    use zbus::interface;

    /// What was asked for and not taken back yet, with its kinds for GNOME.
    pub type Asked = Arc<Mutex<Vec<(&'static str, u32)>>>;

    fn note(asked: &Asked, name: &'static str, kinds: u32, reason: &str) -> u32 {
        assert_eq!(reason, boomrust::platform::awake::REASON);
        asked.lock().unwrap().push((name, kinds));
        7
    }

    fn take_back(asked: &Asked, name: &'static str, number: u32) {
        assert_eq!(number, 7);
        let mut asked = asked.lock().unwrap();
        let at = asked.iter().position(|(other, _)| *other == name);
        asked.remove(at.unwrap());
    }

    pub struct Session(pub Asked);

    #[interface(name = "org.gnome.SessionManager")]
    impl Session {
        fn inhibit(&self, _app: String, _window: u32, reason: String, kinds: u32) -> u32 {
            note(&self.0, "session", kinds, &reason)
        }

        fn uninhibit(&self, number: u32) {
            take_back(&self.0, "session", number);
        }
    }

    pub struct Power(pub Asked);

    #[interface(name = "org.freedesktop.PowerManagement.Inhibit")]
    impl Power {
        fn inhibit(&self, _app: String, reason: String) -> u32 {
            note(&self.0, "power", 0, &reason)
        }

        fn un_inhibit(&self, number: u32) {
            take_back(&self.0, "power", number);
        }
    }

    pub struct Display(pub Asked);

    #[interface(name = "org.freedesktop.ScreenSaver")]
    impl Display {
        fn inhibit(&self, _app: String, reason: String) -> u32 {
            note(&self.0, "display", 0, &reason)
        }

        fn un_inhibit(&self, number: u32) {
            take_back(&self.0, "display", number);
        }
    }
}

/// Keeps the computer awake in every way that desktops have, and crashes at the end.
fn keep_awake(program: &mut Program) {
    use services::{Asked, Display, Power, Session};
    use zbus::connection::Builder;
    let file = SettingsFile::new(program.folder.path().join("settings.toml"));
    let set = |switch, on| file.save(&Change::Switch(switch, on)).unwrap();
    set(Switch::KeepAwake, true);
    let check = |asked: &Asked, with_display: &[(&str, u32)], without: &[(&str, u32)]| {
        let now = |right: &[(&str, u32)]| *asked.lock().unwrap() == *right;
        set(Switch::DisplaySleeps, false);
        program.run(&["awake", "1h"]);
        wait_until("it to stay awake", || now(with_display));
        set(Switch::DisplaySleeps, true);
        program.run(&["awake", "on"]);
        wait_until("the display to be let go", || now(without));
        program.run(&["awake"]);
        wait_until("it to be over", || now(&[]));
    };
    let asked = Asked::default();
    let gnome = zbus::block_on(async {
        Builder::session()
            .serve_at("/org/gnome/SessionManager", Session(asked.clone()))
            .name("org.gnome.SessionManager")
            .build()
            .await
    });
    match gnome {
        Ok(_gnome) => check(&asked, &[("session", 12)], &[("session", 4)]),
        Err(error) => println!("skipped: this desktop has the one of GNOME itself: {error}"),
    }
    let others = zbus::block_on(async {
        Builder::session()
            .serve_at(
                "/org/freedesktop/PowerManagement/Inhibit",
                Power(asked.clone()),
            )
            .serve_at("/org/freedesktop/ScreenSaver", Display(asked.clone()))
            .name("org.freedesktop.PowerManagement")
            .name("org.freedesktop.ScreenSaver")
            .build()
            .await
    });
    match others {
        Ok(_others) => check(&asked, &[("power", 0), ("display", 0)], &[("power", 0)]),
        Err(error) => println!("skipped: this desktop has the other two itself: {error}"),
    }
    let list = || {
        let answer = Command::new("systemd-inhibit").arg("--list").output();
        answer.map_or_else(
            |_| String::new(),
            |answer| String::from_utf8_lossy(&answer.stdout).into_owned(),
        )
    };
    if list().is_empty() {
        println!("skipped: there is no logind that could keep it awake");
        return;
    }
    let number = program.child.id().to_string();
    let is_listed = || {
        let list = list();
        let mut lines = list.lines().filter(|line| line.contains("boomrust"));
        lines.any(|line| line.split_whitespace().any(|word| word == number))
    };
    assert!(!is_listed());
    program.run(&["awake", "2h"]);
    wait_until("logind to list it", is_listed);
    program.run(&["awake", "off"]);
    wait_until("logind to forget it", || !is_listed());
    program.run(&["awake", "on"]);
    wait_until("logind to list it again", is_listed);
    program.child.kill().unwrap();
    program.child.wait().unwrap();
    wait_until("logind to forget it after a crash", || !is_listed());
    println!("ok: the system knows that boomrust keeps the computer awake, and when it is over");
}

/// Copies something, like another program would.
fn copy(kind: &str, bytes: &[u8]) {
    use std::io::{BufRead, Write};
    let mut child = Command::new(program())
        .args(["--serve-clipboard", kind])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let mut line = String::new();
    let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "ready\n");
    // It ends when something else is copied.
    std::thread::spawn(move || child.wait());
}

/// KDE has a store of its own, and asks for a password the first time that somebody keeps something there.
fn make_wallet(desktop: &Desktop) {
    let has_place = || {
        let (name, path) = ("org.freedesktop.secrets", "/org/freedesktop/secrets");
        let interface = Some("org.freedesktop.Secret.Service");
        let answer = zbus::block_on(async {
            let connection = zbus::Connection::session().await?;
            connection
                .call_method(Some(name), path, interface, "ReadAlias", &"default")
                .await
        });
        let answer = answer.unwrap();
        let body = answer.body();
        let place: zbus::ObjectPath = body.deserialize().unwrap();
        place.as_str() != "/"
    };
    if std::env::var_os("KDE_SESSION_VERSION").is_none() || has_place() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    for tool in Switch::TOOLS {
        let on = tool == Switch::ClipboardHistory;
        file.save(&Change::Switch(tool, on)).unwrap();
    }
    file.save(&Change::Switch(Switch::SaveHistory, true))
        .unwrap();
    let program = Program {
        child: Program::spawn(folder.path()),
        folder,
    };
    wait_until("the question of KDE", || !desktop.is_free());
    sleep(Duration::from_secs(2));
    desktop.keep("6-wallet");
    // The simple kind of wallet, and "Finish".
    for at in [(503, 386), (747, 571)] {
        desktop.click(at);
        sleep(Duration::from_secs(1));
    }
    // No password, and "Yes" to that.
    for _ in 0..2 {
        desktop.keys(&[ENTER]);
        sleep(Duration::from_secs(1));
    }
    wait_until("the wallet", &has_place);
    wait_until("the end of the question", || desktop.is_free());
    drop(program);
    println!("ok: KDE asks for a password, and has a place for the key then");
}

/// Sorts the lines of a copied text, with the keyboard only.
fn change_text(desktop: &Desktop, program: &Program) {
    copy("text", b"pears\napples\nbananas");
    program.run(&["change"]);
    wait_until("the window", || {
        program.helper("--window main").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    // From the search to what can be done with the text, and there to the third change. Without a history, as
    // on GNOME, nothing can be pinned or removed.
    let steps = match clipboard_watch::problem() {
        None => 4,
        Some(_) => 2,
    };
    for _ in 0..steps {
        desktop.keys(&[TAB]);
    }
    for _ in 0..3 {
        desktop.keys(&[RIGHT]);
    }
    sleep(Duration::from_millis(500));
    desktop.keep("5-change");
    desktop.keys(&[ENTER]);
    wait_until("the new text", || {
        clipboard::text().is_some_and(|text| text == "apples\nbananas\npears")
    });
    close_main(desktop, program);
    println!("ok: copied text is changed");
}

/// Finds a port of this test with the arrow keys, and copies the address.
fn port_finder(desktop: &Desktop, program: &Program) {
    // A low one, so it is one of the first in the list.
    let listener = (1024..).find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok());
    let port = listener.as_ref().unwrap().local_addr().unwrap().port();
    let mine = |open: &boomrust::core::ports::Open| open.port == port;
    let at = ports::list().unwrap().iter().position(mine);
    program.run(&["ports"]);
    wait_until("the window", || {
        program.helper("--window main").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    // The first step chooses the first one.
    for _ in 0..=at.unwrap() {
        desktop.keys(&[DOWN]);
    }
    sleep(Duration::from_millis(500));
    desktop.keep("5-ports");
    desktop.keys(&[ENTER]);
    let address = format!("localhost:{port}");
    wait_until("the address", || {
        clipboard::text().is_some_and(|text| text == address)
    });
    close_main(desktop, program);
    println!("ok: an open port is found");
}

/// Finds the color picker by its first letter. It starts when the window is gone.
fn quick_search(desktop: &Desktop, program: &Program) {
    program.run(&["search"]);
    wait_until("the window", || {
        program.helper("--window search").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    desktop.keys(&[P]);
    sleep(Duration::from_millis(500));
    desktop.keep("5-search");
    desktop.keys(&[ENTER]);
    wait_until("the window to close", || {
        program.helper("--window search").is_none()
    });
    wait_until("the color picker", || program.helper("--select").is_some());
    sleep(Duration::from_secs(2));
    desktop.keep("5-search-tool");
    desktop.keys(&[ESCAPE]);
    wait_until("the end of the color picker", || desktop.is_free());
    println!("ok: the quick search starts a tool");
}

/// Writes a new snippet with the keyboard, and copies it.
fn text_snippets(desktop: &Desktop, program: &Program) {
    program.run(&["snippets"]);
    wait_until("the window", || {
        program.helper("--window snippets").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    // Two lines, and a name from the first one.
    for held in [
        &[CONTROL, N][..],
        &[ENTER],
        &[P],
        &[ENTER],
        &[C],
        &[CONTROL, ENTER],
    ] {
        desktop.keys(held);
        sleep(Duration::from_millis(500));
    }
    desktop.keep("5-snippets");
    desktop.keys(&[ENTER]);
    wait_until("the window to close", || {
        program.helper("--window snippets").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
    wait_until("the snippet", || {
        clipboard::text().as_deref() == Some("p\nc")
    });
    println!("ok: a snippet is written and copied");
}

/// Opens the system monitor, which should show this computer after a moment.
fn system_monitor(desktop: &Desktop, program: &Program) {
    program.run(&["monitor"]);
    wait_until("the window", || {
        program.helper("--window main").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(6));
    desktop.keep("5-monitor");
    close_main(desktop, program);
    println!("ok: the system monitor opens and closes");
}

/// Opens the page for pictures and closes its window with the keyboard.
fn convert_pictures(desktop: &Desktop, program: &Program) {
    program.run(&["convert"]);
    wait_until("the window", || {
        program.helper("--window main").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    desktop.keep("5-convert");
    close_main(desktop, program);
    println!("ok: the page for pictures opens");
}

fn rename_files(desktop: &Desktop, program: &Program) {
    program.run(&["rename"]);
    wait_until("the window", || {
        program.helper("--window main").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(3));
    desktop.keep("5-rename");
    close_main(desktop, program);
    println!("ok: the page for new names opens");
}

/// A window that a window manager looks after, and that is in front.
fn plain_window(x11: &X11, limits: Option<(i32, i32)>) -> u32 {
    let connection = &x11.connection;
    let window = connection.generate_id().unwrap();
    let look = CreateWindowAux::new().background_pixel(x11.screen.white_pixel);
    let (class, visual) = (WindowClass::INPUT_OUTPUT, x11.screen.root_visual);
    connection
        .create_window(
            0,
            window,
            x11.screen.root,
            200,
            150,
            500,
            300,
            0,
            class,
            visual,
            &look,
        )
        .unwrap();
    let hints = WmSizeHints {
        min_size: limits,
        max_size: limits,
        ..WmSizeHints::new()
    };
    hints.set_normal_hints(connection, window).unwrap();
    connection.map_window(window).unwrap();
    x11.finish().unwrap();
    let root = x11.screen.root;
    wait_until("the window in front", || {
        let kind = AtomEnum::WINDOW;
        x11.numbers(root, x11.atoms._NET_ACTIVE_WINDOW, kind) == [window]
    });
    sleep(Duration::from_millis(300));
    window
}

fn snap_windows(desktop: &Desktop) {
    let x11 = &desktop.x11;
    if has_wayland() {
        assert!(front_window::problem().is_some());
        return println!(
            "skipped: moving the windows of others, because Wayland does not allow it"
        );
    }
    let close = |window: u32| {
        x11.connection.destroy_window(window).unwrap();
        x11.finish().unwrap();
        wait_until("the end of the window", || desktop.is_free());
    };
    let free = x11.free_areas()[0];
    let window = plain_window(x11, None);
    let pause = || sleep(Duration::from_millis(30));
    let frame = || x11.frame(window).unwrap();
    super::tools::snap_windows(&self::program(), free, frame, pause);
    close(window);
    // One that always has the same size only moves. This is the same call, without a second process.
    let window = plain_window(x11, Some((500, 300)));
    let front = front_window::find().unwrap();
    assert!(front.window.id == window && !front.window.is_sizable && !front.window.is_maximized);
    let start = front.window.frame;
    let target = PointRect {
        x: start.x + 40.0,
        y: start.y + 50.0,
        ..start
    };
    assert_eq!(front.put(target), Ok(target));
    // Going back from a maximized window.
    close(window);
    let window = plain_window(x11, None);
    front_window::find().unwrap().maximize();
    wait_until("a maximized window", || {
        front_window::find().unwrap().window.is_maximized
    });
    let front = front_window::find().unwrap();
    let now = front.put(start).unwrap();
    assert!(is_near(now, start), "{now:?}, not {start:?}");
    assert!(!front_window::find().unwrap().window.is_maximized);
    close(window);
    println!("ok: a window with one size only moves, and a maximized one gets smaller");
}

/// Finds an old copy in the window and copies it again, with the keyboard only.
fn clipboard_history(desktop: &Desktop) {
    if let Some(problem) = clipboard_watch::problem() {
        println!("skipped: the clipboard history, because: {problem}");
        return;
    }
    let text = |text: &str| copy("text", text.as_bytes());
    let picture = |picture: &Picture| {
        copy("picture", &files::encode(picture, Format::Png, 0).unwrap());
    };
    let secret = |text: &str| copy("secret", text.as_bytes());
    super::tools::clipboard_history(&program(), text, picture, Some(&secret));
    // It can still be pasted.
    secret("a password");
    wait_until("the password", || {
        clipboard::text().as_deref() == Some("a password")
    });
    match boomrust::platform::key_store::problem() {
        None => {
            make_wallet(desktop);
            super::tools::saved_history(&program(), text, picture);
        }
        Some(problem) => {
            assert!(
                std::env::var_os("BOOMRUST_KEY_STORE").is_none(),
                "{problem}"
            );
            println!("skipped: a saved clipboard history, because: {problem}");
        }
    }

    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    for tool in Switch::TOOLS {
        let on = tool == Switch::ClipboardHistory;
        file.save(&Change::Switch(tool, on)).unwrap();
    }
    let program = Program {
        child: Program::spawn(folder.path()),
        folder,
    };
    let kept = program.folder.path().join("clipboard");
    wait_until("the clipboard history", || kept.exists());
    sleep(Duration::from_millis(500));
    let colors = [40, 90, 200, 255].repeat(300 * 200);
    for one in ["first of all", "second", "third"] {
        text(one);
        sleep(Duration::from_millis(700));
    }
    picture(&Picture::new(300, 200, colors).unwrap());
    wait_until("the picture", || {
        std::fs::read_dir(&kept).is_ok_and(|files| files.count() == 2)
    });
    let see = |name: &str| {
        program.run(&["history"]);
        wait_until("the window", || {
            program.helper("--window history").is_some() && has_window(desktop)
        });
        sleep(Duration::from_secs(3));
        desktop.keep(name);
    };
    let gone = || {
        wait_until("the window to close", || {
            program.helper("--window history").is_none()
        });
        wait_until("the end of the window", || desktop.is_free());
    };
    see("6-history");
    desktop.keys(&[DOWN]);
    desktop.keys(&[DOWN]);
    desktop.keys(&[ENTER]);
    gone();
    wait_until("the older text", || {
        clipboard::text().is_some_and(|text| text == "second")
    });
    // It is the newest one now, and the picture comes after it.
    sleep(Duration::from_secs(1));
    see("6-history-again");
    desktop.keys(&[DOWN]);
    desktop.keys(&[ENTER]);
    gone();
    wait_until("the picture", || {
        clipboard::picture().is_ok_and(|picture| picture.size() == (300, 200))
    });
    println!("ok: old copies are found and copied again");
}

/// Makes see-through windows possible on X11, as most of its desktops do.
struct Compositor(Option<Child>);

impl Compositor {
    fn start() -> Self {
        if has_wayland() {
            return Self(None);
        }
        assert!(drawing::problem_now().is_some(), "it is not there yet");
        let mut command = Command::new("picom");
        let command = command.args(["--config", "/dev/null", "--backend", "xrender"]);
        let compositor = Self(Some(command.spawn().unwrap()));
        wait_until("the compositor", || drawing::problem_now().is_none());
        compositor
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        if let Some(compositor) = &mut self.0 {
            let _ = compositor.kill();
            let _ = compositor.wait();
        }
    }
}

/// The first color for drawing.
const RED: [u8; 3] = boomrust::core::drawing::COLORS[0].1;

fn is_red(desktop: &Desktop, (x, y): (u32, u32)) -> bool {
    let now = desktop.now();
    let [_, r, g, b] = now.pixels[(y * desktop.size.0 + x) as usize].to_be_bytes();
    [r, g, b] == RED
}

fn start_drawing(desktop: &Desktop, program: &Program) {
    program.run(&["draw"]);
    wait_until("the window for drawing", || {
        program.helper("--window draw").is_some() && !desktop.is_free()
    });
    sleep(Duration::from_secs(1));
}

fn wait_for_end_of_drawing(desktop: &Desktop, program: &Program) {
    wait_until("the end of drawing", || {
        program.helper("--window draw").is_none()
    });
    wait_until("the free screen", || desktop.is_free());
}

/// Draws over everything, captures that, and leaves with the keyboard and with the command.
fn draw_on_screen(desktop: &Desktop, program: &Program) {
    if has_wayland() && !wayland::has_layers() {
        assert!(drawing::problem_now().is_some());
        println!("ok: where no window can be above the others, drawing says so");
        return;
    }
    let _compositor = Compositor::start();
    start_drawing(desktop, program);
    desktop.drag((100, 150), (420, 150));
    wait_until("the line", || is_red(desktop, (260, 150)));
    desktop.keys(&[L]);
    desktop.drag((100, 250), (420, 250));
    wait_until("the second line", || is_red(desktop, (260, 250)));
    desktop.keep("5-draw");
    let id = program.helper("--window draw").unwrap();
    tell_memory("window for drawing", id);
    let work = || {
        let text = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap();
        let numbers = text.rsplit(')').next().unwrap().split_whitespace();
        let times = numbers.skip(11).take(2);
        times.map(|time| time.parse::<u64>().unwrap()).sum::<u64>()
    };
    sleep(Duration::from_secs(1));
    let before = work();
    sleep(Duration::from_secs(3));
    let used = work() - before;
    // In hundredths of a second.
    println!("  {used} of 300 while nothing is drawn");
    assert!(used <= 3, "it works while nothing is drawn");

    // Captures show the drawing, and it stays.
    program.run(&["capture"]);
    wait_until("the capture screen", || {
        program.helper("--select").is_some()
    });
    sleep(Duration::from_secs(2));
    desktop.drag((90, 120), (430, 280));
    sleep(Duration::from_millis(100));
    desktop.keys(&[ENTER]);
    wait_until("the end of the capture", || {
        program.helper("--select").is_none()
    });
    wait_until("the copy", || copied().size() == (341, 161));
    let picture = copied();
    let at = |x: usize, y: usize| picture.rgba().as_chunks::<4>().0[y * 341 + x];
    assert_eq!(at(170, 30)[..3], RED);
    assert_eq!(at(170, 130)[..3], RED);
    sleep(Duration::from_secs(1));
    assert!(is_red(desktop, (260, 150)));
    desktop.keys(&[ESCAPE]);
    wait_for_end_of_drawing(desktop, program);

    start_drawing(desktop, program);
    program.run(&["draw"]);
    wait_for_end_of_drawing(desktop, program);

    // A window that doesn't answer any more goes too.
    start_drawing(desktop, program);
    let id = program.helper("--window draw").unwrap().to_string();
    let status = Command::new("kill").args(["-STOP", &id]).status();
    assert!(status.unwrap().success());
    program.run(&["draw"]);
    wait_for_end_of_drawing(desktop, program);
    println!("ok: drawing is above everything, is in captures, and always ends");
}

fn tray(program: &mut Program) {
    use zbus::connection::Builder;
    let (sender, names) = mpsc::channel();
    let connection = zbus::block_on(async {
        let builder = Builder::session()
            .serve_at("/StatusNotifierWatcher", panel::Watcher(sender))
            .name(panel::NAME);
        builder.build().await
    })
    .unwrap();
    let name = names.recv_timeout(Duration::from_secs(10)).unwrap();
    let call = |method: &'static str, body: (i32, i32, Vec<String>)| {
        let to = Some(name.as_str());
        let on = Some("com.canonical.dbusmenu");
        zbus::block_on(connection.call_method(to, "/MenuBar", on, method, &body)).unwrap()
    };
    let answer = call("GetLayout", (0, -1, Vec::new()));
    let (_, (_, _, lines)): (u32, panel::Layout) = answer.body().deserialize().unwrap();
    let last = lines.last().and_then(|line| line.try_clone().ok()).unwrap();
    let (quit, about, _) = panel::Layout::try_from(last).unwrap();
    // The underscore marks the letter to press.
    let label = about["label"].try_clone().unwrap();
    assert_eq!(String::try_from(label).unwrap(), "_Quit boomrust");
    println!("ok: a panel gets the icon and its menu");
    let body = (quit, "clicked", zbus::Variant::from(0), 0u32);
    let to = Some(name.as_str());
    let on = Some("com.canonical.dbusmenu");
    // It may be gone before it has answered.
    let _ = zbus::block_on(connection.call_method(to, "/MenuBar", on, "Event", &body));
    wait_until("the end of the program", || {
        program.child.try_wait().unwrap().is_some()
    });
    assert!(program.child.wait().unwrap().success());
    println!("ok: Quit in the menu ends it");
}

/// Whether the tray process grows over many captures, half of them copied.
fn soak(desktop: &Desktop, program: &Program, captures: u32) {
    for capture in 0..=captures {
        if capture % 50 == 0 {
            tell_memory(&format!("tray after {capture} more"), program.child.id());
            let folder = |name| std::fs::read_dir(format!("/proc/{}/{name}", program.child.id()));
            let count = |name| folder(name).unwrap().count();
            println!("  {} files, {} threads", count("fd"), count("task"));
        }
        start_capture(desktop, program);
        if capture % 2 == 0 {
            desktop.drag((100, 120), (420, 330));
            sleep(Duration::from_millis(100));
            desktop.keys(&[ENTER]);
        } else {
            desktop.keys(&[ESCAPE]);
        }
        wait_until("the end of the capture", || desktop.is_free());
        wait_until("the process of the capture screen to end", || {
            program.helper("--select").is_none()
        });
    }
}

/// The next time, the shortcut works at once, and no desktop asks again.
fn start_again(desktop: &Desktop, program: &mut Program) {
    program.child = Program::spawn(program.folder.path());
    sleep(Duration::from_secs(6));
    assert!(desktop.is_free(), "nothing opens by itself");
    start_capture(desktop, program);
    desktop.keys(&[ESCAPE]);
    wait_until("the end of the capture", || desktop.is_free());
    println!("ok: after a new start, a capture works without a question");
}

/// Without a driver for Vulkan and OpenGL, a window says what is missing.
fn without_drivers() {
    let mut window = Command::new(program())
        .args(["--window", "settings"])
        .env("VK_DRIVER_FILES", "/none")
        .env("VK_ICD_FILENAMES", "/none")
        .env("__EGL_VENDOR_LIBRARY_FILENAMES", "/none")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/none")
        .env("PATH", "/none")
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    wait_until("the end of the window", || {
        window.try_wait().unwrap().is_some()
    });
    let mut said = String::new();
    let mut from = window.stderr.take().unwrap();
    std::io::Read::read_to_string(&mut from, &mut said).unwrap();
    assert!(said.contains("mesa-vulkan-drivers"), "it said: {said}");
    println!("ok: without a graphics driver, it says what to install");
}

pub fn main() {
    if std::env::var_os("DISPLAY").is_none() {
        println!("skipped: there is no desktop");
        return;
    }
    let desktop = Desktop::new();
    sleep(Duration::from_secs(1));
    // Sway 1.9 puts a full-screen window of X11 in the right place only when it draws again.
    let (width, height) = desktop.size;
    let all = geometry::Area::new(0, 0, width as i32, height as i32);
    desktop.board.show(&desktop.x11, &[all]).unwrap();
    // The pointer goes away only when it moves.
    desktop.move_to((90, 700));
    desktop.move_to((60, 700));
    sleep(Duration::from_millis(200));
    desktop.keep("0-start");
    wait_until("the made-up picture", || desktop.is_free());
    first_start(&desktop);
    let mut program = Program::start();
    // It has tools now that are off at first.
    allow_shortcuts(&desktop, &program, "1-question");
    capture_and_copy(&desktop, &program);
    save(&desktop, &program);
    recent_captures(&desktop, &program);
    command_line(&desktop, &program);
    pick_colors(&desktop, &program);
    ruler(&desktop, &program);
    card(&desktop, &program);
    copy_text(&desktop, &program);
    change_text(&desktop, &program);
    port_finder(&desktop, &program);
    convert_pictures(&desktop, &program);
    rename_files(&desktop, &program);
    quick_search(&desktop, &program);
    text_snippets(&desktop, &program);
    system_monitor(&desktop, &program);
    draw_on_screen(&desktop, &program);
    pin(&desktop, &program);
    measure(&desktop, &program);
    if let Some(captures) = std::env::var("BOOMRUST_SOAK")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        soak(&desktop, &program, captures);
    }
    windows(&desktop, &program);
    if std::env::var_os("BOOMRUST_RECORD").is_some() {
        recording::test(&desktop, &mut program);
        // Without a graphics card, KWin 5 sends no pictures.
        if !recording::is_kde_5() {
            scrolling::test(&desktop, &program);
        }
    }
    tools_off(&desktop, &program);
    tray(&mut program);
    start_again(&desktop, &mut program);
    keep_awake(&mut program);
    drop(program);
    if desktop_keys::keeper() == Keeper::Boomrust {
        super::tools::check(&self::program(), 1, 0);
    }
    snap_windows(&desktop);
    clipboard_history(&desktop);
    super::tools::main_window(&self::program(), |is_open| {
        if !is_open {
            return wait_until("the window to go away", || desktop.is_free());
        }
        wait_until("the main window", || has_window(&desktop));
        sleep(Duration::from_secs(3));
        // The search, Home, Captures, Settings and the first card.
        for key in [TAB, TAB, TAB, TAB, TAB, ENTER] {
            desktop.keys(&[key]);
        }
    });
    wait_until("the end of the main window", || desktop.is_free());
    if !has_wayland() {
        without_drivers();
    }
    // The message at its end stays on the desktop.
    super::tools::timer(&self::program());
    let _ = desktop.x11.connection.destroy_window(desktop.board.window);
    let _ = desktop.x11.finish();
}
