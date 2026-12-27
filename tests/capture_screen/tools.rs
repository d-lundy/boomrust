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
    settings::{Change, SettingsFile, Switch},
    shortcut::{Purpose, Shortcut},
};

/// Keys that no other copy of boomrust has.
const CAPTURE: &str = "cmd+ctrl+alt+shift+f19";
const RECORD: &str = "cmd+ctrl+alt+shift+f20";
const COLOR: &str = "cmd+ctrl+alt+shift+f18";
const TEXT: &str = "cmd+ctrl+alt+shift+f17";
const HISTORY: &str = "cmd+ctrl+alt+shift+f16";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// All but Keep Awake, which has no shortcut and never listens.
const WITH_SHORTCUTS: [Switch; 5] = [
    Switch::Screenshots,
    Switch::Recording,
    Switch::ColorPicker,
    Switch::CopyText,
    Switch::ClipboardHistory,
];

/// Which of them are on.
type Mix = [bool; WITH_SHORTCUTS.len()];

/// It has this folder only while it is on, and looks at the clipboard only then.
const HISTORY_FOLDER: &str = "clipboard";

fn turn(file: &SettingsFile, mix: Mix) {
    for (tool, on) in WITH_SHORTCUTS.into_iter().zip(mix) {
        file.save(&Change::Switch(tool, on)).unwrap();
    }
}

fn wait_until(what: &str, mut is_done: impl FnMut() -> bool) {
    for _ in 0..200 {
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
    ] {
        let keys = keys.parse::<Shortcut>().unwrap();
        file.save(&Change::Shortcut(purpose, Some(keys))).unwrap();
    }
    let expect = |said: &Receiver<String>, mix: Mix| {
        let line = said.recv_timeout(Duration::from_secs(30));
        // Each of them has one.
        let count = mix.into_iter().filter(|on| *on).count();
        // The clipboard history is the last one. It needs no screen.
        let listeners = match mix {
            [false, false, false, false, false] => 0,
            [false, false, false, false, true] => listeners.min(1),
            _ => listeners,
        };
        let right = format!("{} shortcuts, {listeners} listeners", each * count);
        assert_eq!(line, Ok(right), "{mix:?}");
        let has_folder = || folder.path().join(HISTORY_FOLDER).exists();
        wait_until("the clipboard history", || has_folder() == mix[4]);
    };
    file.save(&Change::Switch(Switch::KeepAwake, true)).unwrap();
    // From the start.
    let mix_of = |number: usize| std::array::from_fn(|tool| number >> tool & 1 == 1);
    turn(&file, mix_of(0));
    let (running, said) = start(program, folder.path());
    expect(&said, mix_of(0));
    // While it runs. Every mix once, and each after one with nothing on and after one with others on.
    let all = 1 << WITH_SHORTCUTS.len();
    for number in (1..all).flat_map(|number| [number, 0]).chain(1..all) {
        turn(&file, mix_of(number));
        // It reads the settings before it answers.
        let asked = Command::new(program)
            .arg("settings")
            .env("BOOMRUST_DATA", folder.path())
            .status();
        assert!(asked.unwrap().success());
        expect(&said, mix_of(number));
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
    turn(&file, [true, false, false, false, false]);
    set(Switch::Updates, false);
    // What a crash left behind goes away.
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("7.picture"), "old").unwrap();
    let start = |then| {
        let mut command = Command::new(program);
        command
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
    turn(&file, [false, false, false, false, true]);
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
    turn(&file, [false, false, false, false, true]);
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
