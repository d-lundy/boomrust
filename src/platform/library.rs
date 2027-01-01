//! Keeps the list of saved files, in the tray process. It is read and written each time, so that it costs no
//! memory in between.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::system;
use crate::core::{
    files,
    library::{Library, Saved},
};

const LARGEST: u64 = 4 * 1024 * 1024;

fn file() -> PathBuf {
    system::data_folder().join("saved-files.txt")
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// Without the file, or if it can't be read, the list is empty.
fn load() -> Library {
    files::read_text(&file(), LARGEST)
        .map_or_else(|_| Library::default(), |text| Library::read(&text))
}

/// The files that are still there, newest first. A disk that sleeps or a server that is gone can make this
/// slow, so call it in the background.
pub fn files() -> Vec<Saved> {
    let all = load().into_all().into_iter();
    all.filter(|saved| saved.path.is_file()).collect()
}

fn change(act: impl FnOnce(&mut Library)) {
    let mut library = load();
    act(&mut library);
    // Without it, the list only misses something.
    let _ = files::replace(&file(), library.write().as_bytes());
}

pub fn add(path: PathBuf) {
    change(|library| library.add(path, seconds(SystemTime::now())));
}

/// The file itself stays.
pub fn forget(path: &Path) {
    change(|library| library.forget(path));
}

/// An empty list stays on the disk, so that nothing is put back into it at the next start.
pub fn clear() {
    change(|library| *library = Library::default());
}

/// Does what the settings say. The first time, the list begins with the file that was saved last.
pub fn follow(on: bool, last: Option<&Path>) {
    if !on {
        let _ = fs::remove_file(file());
        return;
    }
    if file().exists() {
        return;
    }
    if let Some(path) = last
        && let Ok(time) = fs::metadata(path).and_then(|about| about.modified())
    {
        change(|library| library.add(path.to_owned(), seconds(time)));
    }
}
