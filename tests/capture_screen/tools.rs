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

/// Which are on, in the order of `Switch::TOOLS`.
type Mix = [bool; Switch::TOOLS.len()];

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
    // From the start.
    let mix_of = |number: usize| std::array::from_fn(|tool| number >> tool & 1 == 1);
    turn(&file, mix_of(0));
    let (running, said) = start(program, folder.path());
    expect(&said, mix_of(0));
    // While it runs. Every mix once, and each after one with nothing on and after one with others on.
    let all = 1 << Switch::TOOLS.len();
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
