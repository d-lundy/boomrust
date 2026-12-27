//! Turns the tools of the real program on and off while it runs, and asks what it still has running.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use boomrust::core::{
    settings::{Change, SettingsFile, Switch},
    shortcut::{Purpose, Shortcut},
};

/// Keys that no other copy of boomrust has.
const CAPTURE: &str = "cmd+ctrl+alt+shift+f19";
const RECORD: &str = "cmd+ctrl+alt+shift+f20";
const COLOR: &str = "cmd+ctrl+alt+shift+f18";
const TEXT: &str = "cmd+ctrl+alt+shift+f17";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Keep Awake is the last one. It has no shortcut and never listens.
const WITH_SHORTCUTS: usize = Switch::TOOLS.len() - 1;

/// Which are on, in the order of `Switch::TOOLS`.
type Mix = [bool; WITH_SHORTCUTS];

fn turn(file: &SettingsFile, mix: Mix) {
    for (tool, on) in Switch::TOOLS.into_iter().zip(mix) {
        file.save(&Change::Switch(tool, on)).unwrap();
    }
}

fn start(program: &str, folder: &Path) -> (Running, Receiver<String>) {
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
            if let Some((_, rest)) = line.split_once("in use: ") {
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
    ] {
        let keys = keys.parse::<Shortcut>().unwrap();
        file.save(&Change::Shortcut(purpose, Some(keys))).unwrap();
    }
    let expect = |said: &Receiver<String>, mix: Mix| {
        let line = said.recv_timeout(Duration::from_secs(30));
        // Each of them has one.
        let count = mix.into_iter().filter(|on| *on).count();
        let listeners = if count > 0 { listeners } else { 0 };
        let right = format!("{} shortcuts, {listeners} listeners", each * count);
        assert_eq!(line, Ok(right), "{mix:?}");
    };
    file.save(&Change::Switch(Switch::KeepAwake, true)).unwrap();
    // From the start.
    let mix_of = |number: usize| std::array::from_fn(|tool| number >> tool & 1 == 1);
    turn(&file, mix_of(0));
    let (running, said) = start(program, folder.path());
    expect(&said, mix_of(0));
    // While it runs. Every mix once, and each after one with nothing on and after one with others on.
    let all = 1 << WITH_SHORTCUTS;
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

/// Keeps the computer awake with the real program. `list` asks the system what the process with this
/// number has asked for: whether the computer stays awake, and whether the display does.
#[cfg(not(target_os = "linux"))]
pub fn keep_awake(program: &str, list: impl Fn(u32) -> (bool, bool)) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    let set = |switch, on| file.save(&Change::Switch(switch, on)).unwrap();
    turn(&file, [false; WITH_SHORTCUTS]);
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
