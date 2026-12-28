//! The programs on this computer, as other lists of them show them, and starting one.

use std::{
    collections::HashSet,
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::core::{
    desktop_entry::{self, Entry},
    files,
    search::{self, Program},
};

/// Links can lead around in a circle.
const DEEPEST: u32 = 8;

pub fn list() -> Vec<Program> {
    let mut known = HashSet::new();
    let mut found = Vec::new();
    // The user's own folder comes first, and a file there replaces one of the same name.
    for folder in folders() {
        look_in(&folder, &folder, DEEPEST, &mut |id, path| {
            if known.insert(id)
                && let Some(entry) = read(path)
            {
                found.push(Program {
                    name: entry.name,
                    place: path.to_string_lossy().into_owned(),
                });
            }
        });
    }
    search::sorted(found)
}

fn folders() -> Vec<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let own = set("XDG_DATA_HOME").map(PathBuf::from);
    let own = own.or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    let all = set("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
    let folders = own.into_iter().chain(std::env::split_paths(&all));
    folders
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("applications"))
        .collect()
}

/// Tells `found` the name that identifies a file, with the folders in it, and its path.
fn look_in(top: &Path, folder: &Path, deeper: u32, found: &mut dyn FnMut(String, &Path)) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if path.extension().is_some_and(|ending| ending == "desktop") {
            let id = path.strip_prefix(top).unwrap_or(&path);
            found(id.to_string_lossy().replace('/', "-"), &path);
        } else if deeper > 0 && path.is_dir() {
            look_in(top, &path, deeper - 1, found);
        }
    }
}

fn read(path: &Path) -> Option<Entry> {
    // boomrust is no program to look for here, because it is already open.
    if path.ends_with("io.github.d-lundy.boomrust.desktop") {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    let languages = desktop_entry::languages(&locale.unwrap_or_default());
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops: Vec<_> = desktops.split(':').collect();
    let entry = desktop_entry::read(&text, &languages, &desktops)?;
    let is_there = entry.needs.as_deref().is_none_or(exists);
    is_there.then_some(entry)
}

/// Whether a program with this name or path can be run.
fn exists(program: &str) -> bool {
    let can_run = |path: &Path| {
        fs::metadata(path)
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return can_run(Path::new(program));
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).any(|folder| can_run(&folder.join(program)))
}

/// Many programs come to the front if they already run.
pub fn start(program: &Program) -> Result<(), String> {
    const GONE: &str = "It is no longer installed.";
    let entry = read(Path::new(&program.place)).ok_or(GONE)?;
    let (first, others) = entry.command.split_first().ok_or(GONE)?;
    let home = || std::env::home_dir().unwrap_or("/".into());
    Command::new(first)
        .args(others)
        .current_dir(entry.folder.map_or_else(home, PathBuf::from))
        // The menu bar process waits until nobody has these any more, and then takes this window for closed.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // What ends boomrust should not end it.
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|error| files::reason(&error))
}
