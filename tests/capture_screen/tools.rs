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

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn turn(file: &SettingsFile, screenshots: bool, recording: bool) {
    for (tool, on) in [
        (Switch::Screenshots, screenshots),
        (Switch::Recording, recording),
    ] {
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
            if let Some(rest) = line.strip_prefix("in use: ") {
                let _ = sender.send(rest.to_owned());
            }
        }
    });
    (Running(child), said)
}

/// With both tools off, nothing may be left. `each` is 1 where boomrust keeps the shortcuts itself,
/// and `listeners` is how many this system needs as long as a tool is on.
pub fn check(program: &str, each: usize, listeners: usize) {
    let folder = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(folder.path().join("settings.toml"));
    file.create().unwrap();
    for (purpose, keys) in [(Purpose::Choose, CAPTURE), (Purpose::Record, RECORD)] {
        let keys = keys.parse::<Shortcut>().unwrap();
        file.save(&Change::Shortcut(purpose, Some(keys))).unwrap();
    }
    let expect = |said: &Receiver<String>, screenshots: bool, recording: bool| {
        let line = said.recv_timeout(Duration::from_secs(30));
        let listeners = if screenshots || recording {
            listeners
        } else {
            0
        };
        let count = each * (usize::from(screenshots) + usize::from(recording));
        let right = format!("{count} shortcuts, {listeners} listeners");
        assert_eq!(
            line,
            Ok(right),
            "screenshots {screenshots}, recording {recording}"
        );
    };
    // From the start.
    turn(&file, false, false);
    let (running, said) = start(program, folder.path());
    expect(&said, false, false);
    // While it runs. Each mix follows each other one.
    const MIXES: [(bool, bool); 12] = [
        (true, false),
        (false, false),
        (false, true),
        (false, false),
        (true, true),
        (false, false),
        (true, true),
        (true, false),
        (false, true),
        (true, false),
        (true, true),
        (false, true),
    ];
    for (screenshots, recording) in MIXES {
        turn(&file, screenshots, recording);
        // It reads the settings before it answers.
        let asked = Command::new(program)
            .arg("settings")
            .env("BOOMRUST_DATA", folder.path())
            .status();
        assert!(asked.unwrap().success());
        expect(&said, screenshots, recording);
    }
    drop(running);
    println!(
        "ok: tools are turned on and off while it runs, and nothing listens for one that is off"
    );
}
