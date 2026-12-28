//! Small questions to the system: folders, the time, Finder.

use std::{
    path::{Path, PathBuf},
    process::Command,
    thread,
};

use objc2_app_kit::{NSSound, NSWorkspace};
use objc2_foundation::{NSArray, NSString, NSURL, ns_string};

pub use super::own_files::*;
use crate::core::files;

const FOLDER: &str = "Library/Application Support/io.github.d-lundy.boomrust";

/// Where boomrust keeps its own files. `BOOMRUST_DATA` replaces it in tests.
pub fn data_folder() -> PathBuf {
    match super::timing::for_tests("BOOMRUST_DATA") {
        Some(folder) => folder.into(),
        None => std::env::home_dir().unwrap_or_default().join(FOLDER),
    }
}

pub fn settings_folder() -> PathBuf {
    data_folder()
}

/// Whether the user asked for fewer movements on the screen.
pub fn wants_less_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Opens a file in the user's text editor.
pub fn open_text(path: &Path) -> Result<(), String> {
    let status = Command::new("/usr/bin/open")
        .arg("-t")
        .arg(path)
        .status()
        .map_err(|error| files::reason(&error))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("It ended with {status}."))
    }
}

/// Opens a page in the user's browser.
pub fn open_page(address: &str) {
    let opened = Command::new("/usr/bin/open").arg(address).spawn();
    if let Ok(mut open) = opened {
        thread::spawn(move || open.wait());
    }
}

/// Plays one of the system's own sounds.
pub fn play_sound() {
    play(ns_string!("Pop"));
}

/// The one for the timer.
pub fn play_alarm() {
    play(ns_string!("Glass"));
}

fn play(name: &NSString) {
    if let Some(sound) = NSSound::soundNamed(name) {
        sound.play();
    }
}

pub fn show_in_finder(path: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_slice(&[&*url]));
}

/// The `.app` this program runs from, if any.
pub fn bundle() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let bundle = program.ancestors().nth(3)?;
    (bundle.extension()? == "app").then(|| bundle.to_owned())
}

/// The shell for the user's own command. As a login shell, it finds programs as in Terminal.
pub const SHELL: [&str; 3] = ["/bin/zsh", "-l", "-c"];

/// Starts boomrust to do what this line asks.
pub fn start_for(request: &str) -> Result<(), String> {
    // Started this way, macOS asks for permissions for boomrust, not for the terminal.
    let started = match bundle() {
        // An editor that stayed open looks to macOS as if boomrust were running, so ask for a
        // new process. If boomrust does run by now, that one passes the request on.
        Some(bundle) => Command::new("/usr/bin/open")
            .arg("-n")
            .arg(bundle)
            .args(["--args", "--request", request])
            .status(),
        None => return start_program(request),
    };
    match started {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("boomrust could not start ({status}).")),
        Err(error) => Err(format!(
            "boomrust could not start. {}",
            files::reason(&error)
        )),
    }
}
