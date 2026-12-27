//! Pictures and text on the clipboard.
//!
//! On Linux the clipboard holds nothing itself: the program that copied something has to hand it
//! over whenever another one asks. A small process of its own does that, so that a copy outlives
//! the window it came from, and ends as soon as something else is copied.

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    thread,
};

use super::{system, wayland::selection as wayland, x11::selection as x11};
use crate::core::{
    files::{self, Format},
    picture::Picture,
};

pub const PNG: &str = "image/png";
const PICTURES: [&str; 3] = [PNG, "image/jpeg", "image/webp"];
const TEXTS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];
const READY: &str = "ready";

pub fn copy_picture(picture: &Picture) -> Result<(), String> {
    hand_over("picture", &files::encode(picture, Format::Png, 0)?)
}

pub fn copy_text(text: &str) -> Result<(), String> {
    hand_over("text", text.as_bytes())
}

/// Starts the process that keeps the copy, and waits until other programs can get it.
fn hand_over(kind: &str, bytes: &[u8]) -> Result<(), String> {
    let failed = |error: std::io::Error| files::reason(&error);
    let mut child = Command::new(system::PROGRAM)
        .args(["--serve-clipboard", kind])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let sent = child.stdin.take().map(|mut input| input.write_all(bytes));
    let mut line = String::new();
    if let Some(output) = child.stdout.take() {
        let _ = BufReader::new(output).read_line(&mut line);
    }
    // Someone has to notice its end, or it would stay on the list of processes.
    thread::spawn(move || child.wait());
    match line.trim_end() {
        READY if matches!(sent, Some(Ok(()))) => Ok(()),
        "" | READY => Err("The clipboard could not be used.".into()),
        reason => Err(reason.into()),
    }
}

/// The process that keeps a copy: `boomrust --serve-clipboard <kind>`.
pub fn serve(kind: &str) -> bool {
    let mut bytes = Vec::new();
    if std::io::stdin().lock().read_to_end(&mut bytes).is_err() {
        return false;
    }
    let kinds = if kind == "text" {
        TEXTS.as_slice()
    } else {
        &[PNG]
    };
    let ready = || {
        println!("{READY}");
        // Nobody reads more than that line.
        let _ = std::io::stdout().flush();
    };
    let served = match system::has_wayland() {
        true => wayland::serve(kinds, &bytes, ready),
        false => None,
    };
    match served.unwrap_or_else(|| x11::serve(kinds, &bytes, ready)) {
        Ok(()) => true,
        Err(reason) => {
            // After a while, nobody listens any more.
            let _ = writeln!(std::io::stdout(), "{reason}");
            false
        }
    }
}

pub fn picture() -> Result<Picture, String> {
    let nothing = "There is no picture on the clipboard.";
    let bytes = read(&PICTURES)?.ok_or(nothing)?;
    files::decode(&bytes)
}

/// The PNG that boomrust has just put on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    read(&[PNG]).ok().flatten()
}

pub fn text() -> Option<String> {
    String::from_utf8(read(&TEXTS).ok().flatten()?).ok()
}

fn read(kinds: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let found = match system::has_wayland() {
        true => wayland::read(kinds),
        false => None,
    };
    found.unwrap_or_else(|| x11::read(kinds))
}
