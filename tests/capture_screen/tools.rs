//! Turns the tools of the real program on and off while it runs, and asks what it still has running.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use boomrust::core::{
    picture::Picture,
    selection::PointRect,
    settings::{Change, SettingsFile, Switch},
    shortcut::{Purpose, Shortcut},
    snap::is_near,
};

/// Keys that no other copy of boomrust has.
const CAPTURE: &str = "cmd+ctrl+alt+shift+f19";
const RECORD: &str = "cmd+ctrl+alt+shift+f20";
const COLOR: &str = "cmd+ctrl+alt+shift+f18";
const TEXT: &str = "cmd+ctrl+alt+shift+f17";
const HISTORY: &str = "cmd+ctrl+alt+shift+f16";
const CHANGE: &str = "cmd+ctrl+alt+shift+f15";
const PORTS: &str = "cmd+ctrl+alt+shift+f14";
const CONVERT: &str = "cmd+ctrl+alt+shift+f13";
const RULER: &str = "cmd+ctrl+alt+shift+f12";
const SEARCH: &str = "cmd+ctrl+alt+shift+f11";
const SNIPPETS: &str = "cmd+ctrl+alt+shift+f10";
const MONITOR: &str = "cmd+ctrl+alt+shift+f9";
const DRAW: &str = "cmd+ctrl+alt+shift+f8";
const SNAP: &str = "cmd+ctrl+alt+shift+f7";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// All but Keep Awake, which has no shortcut and never listens. The first ones need the screen.
const WITH_SHORTCUTS: [Switch; 14] = [
    Switch::Screenshots,
    Switch::Recording,
    Switch::ColorPicker,
    Switch::CopyText,
    Switch::ScreenRuler,
    Switch::ClipboardHistory,
    Switch::ChangeText,
    Switch::PortFinder,
    Switch::ConvertPictures,
    Switch::QuickSearch,
    Switch::TextSnippets,
    Switch::SystemMonitor,
    Switch::DrawOnScreen,
    Switch::SnapWindows,
];
const NEED_SCREEN: usize = 5;

/// Which of them are on.
type Mix = [bool; WITH_SHORTCUTS.len()];

fn only(tool: Switch) -> Mix {
    WITH_SHORTCUTS.map(|other| other == tool)
}

/// It has this folder only while it is on, and looks at the clipboard only then.
const HISTORY_FOLDER: &str = "clipboard";

fn turn(file: &SettingsFile, mix: Mix) {
    for (tool, on) in WITH_SHORTCUTS.into_iter().zip(mix) {
        file.save(&Change::Switch(tool, on)).unwrap();
    }
}

/// Half a minute, because the computers that test this can be very busy.
fn wait_until(what: &str, mut is_done: impl FnMut() -> bool) {
    for _ in 0..600 {
        if is_done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("waited too long for {what}");
}

fn start(program: &str, folder: &Path) -> (Running, Receiver<String>) {
    start_and_hear(program, folder, "in use: ")
}

/// Hears what it says after `topic`.
fn start_and_hear(
    program: &str,
    folder: &Path,
    topic: &'static str,
) -> (Running, Receiver<String>) {
    let mut child = Command::new(program)
        // Started by hand, it would open its window.
        .arg("--at-login")
        .env("BOOMRUST_DATA", folder)
        .env("BOOMRUST_TIMING", "1")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let (sender, said) = channel();
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            if let Some((_, rest)) = line.split_once(topic) {
                let _ = sender.send(rest.to_owned());
            }
        }
    });
    (Running(child), said)
}

/// With all tools off, nothing may be left. `each` is 1 where boomrust keeps the shortcuts itself,
/// and `listeners` is how many this system needs as long as a tool is on.
pub fn check(program: &str, each: usize, listeners: usize) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    for (purpose, keys) in [
        (Purpose::Choose, CAPTURE),
        (Purpose::Record, RECORD),
        (Purpose::Color, COLOR),
        (Purpose::Text, TEXT),
        (Purpose::History, HISTORY),
        (Purpose::Change, CHANGE),
        (Purpose::Ports, PORTS),
        (Purpose::Convert, CONVERT),
        (Purpose::Ruler, RULER),
        (Purpose::Search, SEARCH),
        (Purpose::Snippets, SNIPPETS),
        (Purpose::Monitor, MONITOR),
        (Purpose::Draw, DRAW),
        (Purpose::SnapLeft, SNAP),
    ] {
        let keys = keys.parse::<Shortcut>().unwrap();
        file.save(&Change::Shortcut(purpose, Some(keys))).unwrap();
    }
    let expect = |said: &Receiver<String>, mix: Mix| {
        let line = said.recv_timeout(Duration::from_secs(30));
        // Each of them has one.
        let count = mix.into_iter().filter(|on| *on).count();
        let listeners = if mix[..NEED_SCREEN].contains(&true) {
            listeners
        } else {
            listeners.min(count.min(1))
        };
        let right = format!("{} shortcuts, {listeners} listeners", each * count);
        assert_eq!(line, Ok(right), "{mix:?}");
        let has_folder = || folder.path().join(HISTORY_FOLDER).exists();
        wait_until("the clipboard history", || has_folder() == mix[5]);
    };
    file.save(&Change::Switch(Switch::KeepAwake, true)).unwrap();
    // From the start.
    let none: Mix = [false; _];
    turn(&file, none);
    let (running, said) = start(program, folder.path());
    expect(&said, none);
    // While it runs: each alone, after nothing and after another one, then one more each time until all are
    // on, and all without one.
    let up_to = |tool| std::array::from_fn(|other| other <= tool);
    let without = |tool| std::array::from_fn(|other| other != tool);
    let tools = || 0..WITH_SHORTCUTS.len();
    let mixes = tools()
        .flat_map(|tool| [only(WITH_SHORTCUTS[tool]), none])
        .chain(WITH_SHORTCUTS.map(only))
        .chain(tools().map(up_to))
        .chain(tools().map(without));
    for mix in mixes {
        turn(&file, mix);
        // It reads the settings before it answers.
        let asked = Command::new(program)
            .arg("settings")
            .env("BOOMRUST_DATA", folder.path())
            .status();
        assert!(asked.unwrap().success());
        expect(&said, mix);
    }
    drop(running);
    println!(
        "ok: tools are turned on and off while it runs, and nothing listens for one that is off"
    );
}

/// The pictures in this folder, if all of them have their preview.
#[cfg(not(target_os = "macos"))]
pub fn kept_pictures(folder: &Path) -> Option<usize> {
    let count = std::fs::read_dir(folder).map_or(0, |files| files.count());
    count.is_multiple_of(2).then_some(count / 2)
}

/// Nobody can see in these files what they are.
pub fn check_encrypted(folder: &Path) {
    for file in std::fs::read_dir(folder).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        let shows = bytes
            .windows(4)
            .any(|part| part == b"\x89PNG" || part == b"IHDR");
        assert!(!shows, "pictures are encrypted");
    }
}

/// Captures with the real program, which keeps that until the user turns it off.
#[cfg(windows)]
pub fn recent_captures(program: &str) {
    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join("recent");
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    let set = |switch, on| file.save(&Change::Switch(switch, on)).unwrap();
    turn(&file, only(Switch::Screenshots));
    set(Switch::Updates, false);
    // What a crash left behind goes away.
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("7.picture"), "old").unwrap();
    let start = |then| {
        let mut command = Command::new(program);
        command
            .arg("--at-login")
            .env("BOOMRUST_DATA", folder.path())
            .env("BOOMRUST_BENCH", "1")
            .env("BOOMRUST_THEN", then);
        Running(command.spawn().unwrap())
    };
    let running = start("edit");
    wait_until("the old files to go", || !kept.exists());
    std::thread::sleep(Duration::from_secs(5));
    assert!(!kept.exists(), "nothing is kept unless the user wants it");
    drop(running);

    set(Switch::RecentCaptures, true);
    let running = start("edit");
    wait_until("a capture", || kept_pictures(&kept) == Some(1));
    check_encrypted(&kept);
    set(Switch::RecentCaptures, false);
    let mut command = Command::new(program);
    let command = command.arg("settings").env("BOOMRUST_DATA", folder.path());
    assert!(command.status().unwrap().success());
    wait_until("everything to be forgotten", || !kept.exists());
    drop(running);
    println!("ok: recent captures are kept if the user wants that, encrypted");
}

/// Changes copied text in the real window, which presses its keys itself. `copy_secret` is as below.
#[cfg(not(target_os = "linux"))]
pub fn change_text(
    program: &str,
    copy_text: impl Fn(&str),
    text_now: impl Fn() -> Option<String>,
    copy_secret: Option<&dyn Fn(&str)>,
) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::ChangeText));
    file.save(&Change::Switch(Switch::Updates, false)).unwrap();
    let start = |arguments: &[&str], keys: &str| {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .env("BOOMRUST_DATA", folder.path())
            .env("BOOMRUST_KEYS", keys)
            // It closes when this does.
            .stdin(Stdio::piped());
        Running(command.spawn().unwrap())
    };
    copy_text("pears\napples\nbananas");
    // The text is there a moment after the page. Going there again would only start over.
    let page = "cmd-4 wait wait";
    let running = start(&[], &format!("{page} tab tab right right right enter"));
    std::thread::sleep(Duration::from_secs(2));
    let mut asked = Command::new(program);
    let asked = asked.arg("change").env("BOOMRUST_DATA", folder.path());
    assert!(asked.status().unwrap().success());
    wait_until("the new text", || {
        text_now().is_some_and(|text| text == "apples\nbananas\npears")
    });
    drop(running);
    if let Some(copy_secret) = copy_secret {
        copy_secret("secret");
        let mut window = start(&["--window", "main"], &format!("{page} enter cmd-w"));
        wait_until("the window to close", || {
            window.0.try_wait().unwrap().is_some()
        });
        assert_eq!(text_now(), None, "a secret stays one");
    }
    println!("ok: copied text is changed");
}

/// Covers the screen for drawing, and leaves in each way that needs no mouse. `is_covered` says whether a
/// click in the middle of the screen would go to the process with this number.
#[cfg(not(target_os = "linux"))]
pub fn draw_on_screen(program: &str, is_covered: impl Fn(u32) -> bool) {
    let start = |keys: &str| {
        let folder = tempfile::tempdir().unwrap();
        let mut command = Command::new(program);
        command
            .args(["--window", "draw"])
            .env("BOOMRUST_DATA", folder.path())
            .env("BOOMRUST_KEYS", keys)
            .stdin(Stdio::piped());
        (Running(command.spawn().unwrap()), folder)
    };
    let wait_for_end = |mut window: Running| {
        wait_until("the end of drawing", || {
            window.0.try_wait().unwrap().is_some()
        });
        assert!(window.0.wait().unwrap().success());
    };
    let (mut window, _folder) = start("a l");
    let number = window.0.id();
    // Also where nothing is drawn, a click must not go to what is below.
    wait_until("the window for drawing", || is_covered(number));
    // The end of boomrust closes this.
    drop(window.0.stdin.take());
    wait_for_end(window);
    assert!(!is_covered(number));
    let (window, _folder) = start("a escape");
    wait_for_end(window);
    println!("ok: drawing covers the screen until Esc or the end of boomrust");
}

/// Moves a window with the command, and back. It belongs to the test, is in front and can have any size.
/// `frame` says where it is, and `pass` lets it answer meanwhile, and may bring it to the front again.
/// `free` is what a display has left for it.
pub fn snap_windows(
    program: &str,
    free: PointRect,
    frame: impl Fn() -> PointRect,
    pass: impl Fn(),
) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::SnapWindows));
    file.save(&Change::Switch(Switch::Updates, false)).unwrap();
    let data = |command: &mut Command| command.env("BOOMRUST_DATA", folder.path()).spawn().unwrap();
    let running = Running(data(Command::new(program).arg("--at-login")));
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        pass();
    }
    let go = |place: &str, wanted: PointRect| {
        pass();
        let mut asked = Running(data(Command::new(program).args(["snap", place])));
        let start = std::time::Instant::now();
        while asked.0.try_wait().unwrap().is_none() || !is_near(frame(), wanted) {
            pass();
            let now = frame();
            assert!(
                start.elapsed().as_secs() < 20,
                "{place}: {now:?}, not {wanted:?}"
            );
        }
        assert!(asked.0.wait().unwrap().success());
    };
    let before = frame();
    let (width, height) = ((free.width / 2.0).floor(), (free.height / 2.0).floor());
    let left = PointRect { width, ..free };
    go("left", left);
    let right = PointRect {
        x: free.x + width,
        width: free.width - width,
        ..free
    };
    go("right", right);
    go("full", free);
    go("top-left", PointRect { height, ..left });
    let corner = PointRect {
        y: free.y + height,
        height: free.height - height,
        ..right
    };
    go("bottom-right", corner);
    go("back", before);
    drop(running);
    println!("ok: the window in front goes where it should, and back");
}

/// Finds a port of this test in the real window, which presses its keys itself, and copies the address.
#[cfg(not(target_os = "linux"))]
pub fn port_finder(program: &str, text_now: impl Fn() -> Option<String>) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::PortFinder));
    file.save(&Change::Switch(Switch::Updates, false)).unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let mut keys: Vec<_> = port.chars().map(String::from).collect();
    keys.push("enter".into());
    let mut command = Command::new(program);
    command
        .arg("--at-login")
        .env("BOOMRUST_DATA", folder.path())
        .env("BOOMRUST_KEYS", keys.join(" "));
    let running = Running(command.spawn().unwrap());
    std::thread::sleep(Duration::from_secs(2));
    let mut asked = Command::new(program);
    let asked = asked.arg("ports").env("BOOMRUST_DATA", folder.path());
    assert!(asked.status().unwrap().success());
    let address = format!("localhost:{port}");
    wait_until("the address", || {
        text_now().is_some_and(|text| text == address)
    });
    drop(running);
    println!("ok: an open port is found");
}

/// Copies things while the real program keeps a history. `copy_secret` copies a text the way a password
/// manager does, where the test can.
pub fn clipboard_history(
    program: &str,
    copy_text: impl Fn(&str),
    copy_picture: impl Fn(&Picture),
    copy_secret: Option<&dyn Fn(&str)>,
) {
    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join(HISTORY_FOLDER);
    let files = || std::fs::read_dir(&kept).map_or(0, |files| files.count());
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::ClipboardHistory));
    file.save(&Change::Switch(Switch::Updates, false)).unwrap();
    // What a crash left behind goes away.
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("7.picture"), "old").unwrap();
    copy_text("from before");
    let topic = "history: ";
    let (running, said) = start_and_hear(program, folder.path(), topic);
    let next = |said: &Receiver<String>| said.recv_timeout(Duration::from_secs(30));
    let is = |entries: u32, pictures: u32| Ok(format!("{entries} entries, {pictures} pictures"));
    assert_eq!(next(&said), is(0, 0), "what was there before is not kept");
    assert_eq!(files(), 0);
    copy_text("one");
    assert_eq!(next(&said), is(1, 0));
    if let Some(copy_secret) = copy_secret {
        copy_secret("a password");
        let more = said.recv_timeout(Duration::from_secs(3));
        assert!(more.is_err(), "a secret is not kept: {more:?}");
    }
    copy_text("two");
    assert_eq!(next(&said), is(2, 0));
    copy_text("one");
    assert_eq!(next(&said), is(2, 0), "the same text is there only once");

    let picture = Picture::new(400, 300, [200, 40, 20, 255].repeat(400 * 300)).unwrap();
    copy_picture(&picture);
    assert_eq!(next(&said), is(3, 1));
    assert_eq!(files(), 2, "the picture and a small one");
    check_encrypted(&kept);

    // Off means that nothing is left, and nothing new is kept.
    let ask = |word: &str| {
        let mut command = Command::new(program);
        let command = command.arg(word).env("BOOMRUST_DATA", folder.path());
        assert!(command.status().unwrap().success());
    };
    file.save(&Change::Switch(Switch::ClipboardHistory, false))
        .unwrap();
    ask("settings");
    assert_eq!(next(&said), is(0, 0));
    assert!(!kept.exists());
    copy_text("three");
    let more = said.recv_timeout(Duration::from_secs(2));
    assert!(more.is_err(), "nothing is kept while it is off: {more:?}");

    file.save(&Change::Switch(Switch::ClipboardHistory, true))
        .unwrap();
    ask("settings");
    assert_eq!(next(&said), is(0, 0));
    copy_picture(&picture);
    assert_eq!(next(&said), is(1, 1));
    // Quitting forgets everything too. After a crash, the next start does.
    if cfg!(target_os = "linux") {
        ask("quit");
        wait_until("the files to be deleted", || !kept.exists());
    }
    drop(running);
    let (running, said) = start_and_hear(program, folder.path(), topic);
    assert_eq!(next(&said), is(0, 0));
    assert_eq!(files(), 0);
    drop(running);
    println!("ok: what is copied is kept until the end, encrypted, and secrets never are");
}

/// Keeps the clipboard history over a crash, encrypted, until the user does not want that any more.
pub fn saved_history(program: &str, copy_text: impl Fn(&str), copy_picture: impl Fn(&Picture)) {
    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join(HISTORY_FOLDER);
    let list = kept.join("0.list");
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::ClipboardHistory));
    let set = |switch, on| file.save(&Change::Switch(switch, on)).unwrap();
    set(Switch::Updates, false);
    set(Switch::SaveHistory, true);
    let start = || start_and_hear(program, folder.path(), "history: ");
    let next = |said: &Receiver<String>| said.recv_timeout(Duration::from_secs(30));
    let is = |entries: u32, pictures: u32| Ok(format!("{entries} entries, {pictures} pictures"));
    let follow = || {
        let mut command = Command::new(program);
        let command = command.arg("settings").env("BOOMRUST_DATA", folder.path());
        assert!(command.status().unwrap().success());
    };
    // It is written right after the program says how many there are.
    let read = || std::fs::read(&list).ok();
    let settle = |before: Option<Vec<u8>>| {
        wait_until("the list to be written", || read() != before);
        std::thread::sleep(Duration::from_secs(1));
    };

    let (running, said) = start();
    assert_eq!(next(&said), is(0, 0));
    copy_text("a secret plan");
    assert_eq!(next(&said), is(1, 0));
    let picture = Picture::new(200, 100, [9, 40, 20, 255].repeat(200 * 100)).unwrap();
    let before = read();
    copy_picture(&picture);
    assert_eq!(next(&said), is(2, 1));
    settle(before);
    drop(running);
    for file in std::fs::read_dir(&kept).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(6).any(|part| part == b"secret"));
    }

    // While nobody knows what the user wants, it is not used, but not deleted either. That shows a
    // message, so it is not for the screen of a user.
    if std::env::var_os("CI").is_some() {
        let right = std::fs::read_to_string(file.path()).unwrap();
        let wrong = right.replace("save = true", "save = 3");
        assert_ne!(right, wrong);
        std::fs::write(file.path(), wrong).unwrap();
        let (mut running, _) = self::start(program, folder.path());
        std::thread::sleep(Duration::from_secs(2));
        assert!(running.0.try_wait().unwrap().is_none() && list.exists());
        drop(running);
        std::fs::write(file.path(), right).unwrap();
    }

    let (running, said) = start();
    assert_eq!(next(&said), is(2, 1), "it is there after a crash");
    set(Switch::SaveHistory, false);
    follow();
    assert_eq!(next(&said), is(2, 1), "it stays until the end");
    assert!(!list.exists(), "what was saved is gone at once");
    drop(running);
    let (running, said) = start();
    assert_eq!(next(&said), is(0, 0));

    set(Switch::SaveHistory, true);
    follow();
    assert_eq!(next(&said), is(0, 0));
    let before = read();
    copy_text("one");
    assert_eq!(next(&said), is(1, 0));
    settle(before);
    drop(running);
    let (running, said) = start();
    assert_eq!(next(&said), is(1, 0));
    set(Switch::ClipboardHistory, false);
    follow();
    assert_eq!(next(&said), is(0, 0));
    assert!(!kept.exists(), "without the tool, nothing stays");
    drop(running);
    println!("ok: the clipboard history stays only as long as the user wants, encrypted");
}

/// Keeps the computer awake with the real program. `list` asks the system what the process with this
/// number has asked for: whether the computer stays awake, and whether the display does.
#[cfg(not(target_os = "linux"))]
pub fn keep_awake(program: &str, list: impl Fn(u32) -> (bool, bool)) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    let set = |switch, on| file.save(&Change::Switch(switch, on)).unwrap();
    turn(&file, [false; WITH_SHORTCUTS.len()]);
    set(Switch::Confirmations, false);
    set(Switch::KeepAwake, true);
    let (running, said) = start(program, folder.path());
    let nothing = said.recv_timeout(Duration::from_secs(30));
    assert_eq!(nothing, Ok("0 shortcuts, 0 listeners".into()));
    let ask = |words: &[&str]| {
        let mut command = Command::new(program);
        let command = command.args(words).env("BOOMRUST_DATA", folder.path());
        assert!(command.status().unwrap().success());
    };
    let number = running.0.id();
    let expect = |right: (bool, bool), when: &str| {
        let mut now = (false, false);
        for _ in 0..50 {
            now = list(number);
            if now == right {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(now, right, "{when}");
    };
    expect((false, false), "before");
    ask(&["awake", "1h"]);
    expect((true, true), "for an hour");
    set(Switch::DisplaySleeps, true);
    ask(&["awake", "2h"]);
    expect((true, false), "without the display");
    ask(&["awake"]);
    expect((false, false), "stopped");
    ask(&["awake"]);
    expect((true, false), "until it is stopped");
    set(Switch::KeepAwake, false);
    // It reads the settings before it answers.
    ask(&["settings"]);
    expect((false, false), "with the tool off");
    set(Switch::KeepAwake, true);
    ask(&["awake", "on"]);
    expect((true, false), "again");
    // This ends it without any chance to clean up.
    drop(running);
    expect((false, false), "after a crash");
    println!("ok: the system lists boomrust while it keeps the computer awake, and not after that");
}

/// The first timer is stopped and the second one is replaced, so only the third one says something.
pub fn timer(program: &str) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, [false; WITH_SHORTCUTS.len()]);
    file.save(&Change::Switch(Switch::Timer, true)).unwrap();
    let (running, said) = start_and_hear(program, folder.path(), "timer: ");
    let ask = |time: &str| {
        let mut command = Command::new(program);
        let command = command.args(["timer", time]);
        let status = command.env("BOOMRUST_DATA", folder.path()).status();
        assert!(status.unwrap().success());
    };
    // Until then, it may still start.
    std::thread::sleep(Duration::from_secs(2));
    for time in ["4s", "off", "5s", "6s"] {
        ask(time);
    }
    let first = said.recv_timeout(Duration::from_secs(30));
    assert_eq!(first, Ok("Your timer for 6 seconds is over.".into()));
    drop(running);
    println!("ok: only the last timer says that the time is up");
}

/// The main window goes away for a capture, and the process behind it opens it again afterwards. It
/// presses its keys itself, in each window that opens. Only a debug build does that, so `press` can do
/// it instead. What it gets is whether the window is there.
pub fn main_window(program: &str, press: impl Fn(bool)) {
    use std::io::{BufRead, BufReader, Write};

    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    turn(&file, only(Switch::Screenshots));
    let mut window = Command::new(program);
    let window = window
        .args(["--window", "main"])
        .env("BOOMRUST_DATA", folder.path())
        // The search, Home, Captures, Settings and the first card.
        .env("BOOMRUST_KEYS", "tab tab tab tab tab enter")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut window = Running(window.spawn().unwrap());
    let mut to = window.0.stdin.take().unwrap();
    let said = BufReader::new(window.0.stdout.take().unwrap());
    let (sender, asked) = channel();
    std::thread::spawn(move || {
        let lines = said.lines().map_while(Result::ok);
        for line in lines.filter(|line| line.starts_with("do ")) {
            let _ = sender.send(line);
        }
    });
    for _ in 0..3 {
        press(true);
        // Without a limit, a window that asks for nothing would stop the test for hours.
        let asked = asked.recv_timeout(Duration::from_secs(30));
        assert_eq!(asked.as_deref(), Ok("do capture choose"));
        std::thread::sleep(Duration::from_millis(500));
        press(false);
        assert!(window.0.try_wait().unwrap().is_none(), "it waits");
        writeln!(to, "resume").unwrap();
    }
    // It is open again, and ends with the other side.
    drop(to);
    wait_until("the window to end", || {
        window.0.try_wait().unwrap().is_some()
    });
    println!("ok: the main window goes away for a capture, and comes back");
}
