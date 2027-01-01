//! Which programs wait for others on which port. Everybody can read which ports are open, but whose they are
//! only for the programs of this user.

use std::{collections::HashMap, fs, path::Path};

#[path = "../unix/ports.rs"]
mod ending;

pub use ending::{end, end_named};

use crate::core::{
    files,
    ports::{self, Open},
};

pub fn list() -> Result<Vec<Open>, String> {
    let four = fs::read_to_string("/proc/net/tcp").map_err(|error| files::reason(&error))?;
    // Missing where the long addresses are turned off.
    let six = fs::read_to_string("/proc/net/tcp6").unwrap_or_default();
    let found: Vec<_> = four
        .lines()
        .chain(six.lines())
        .filter_map(ports::read_line)
        .collect();
    let owners = owners();
    let all = found.into_iter().map(|(port, is_public, socket)| Open {
        port,
        process: owners.get(&socket).cloned(),
        is_public,
    });
    Ok(ports::sorted(all.collect()))
}

/// The numbers of all programs.
pub fn processes() -> impl Iterator<Item = u32> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|entry| entry.file_name().to_str()?.parse().ok())
}

/// The program of each socket, as far as the system tells.
fn owners() -> HashMap<u64, (u32, String)> {
    let mut owners = HashMap::new();
    for number in processes() {
        let folder = Path::new("/proc").join(number.to_string());
        let mut known = None;
        for file in fs::read_dir(folder.join("fd"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(target) = fs::read_link(file.path()) else {
                continue;
            };
            let socket = target.to_str().and_then(|target| {
                target
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()
            });
            if let Some(socket) = socket {
                let name = known.get_or_insert_with(|| name(&folder));
                // After a fork, several have it. The first one is usually the one that started the others.
                let owner = owners
                    .entry(socket)
                    .or_insert_with(|| (number, name.clone()));
                if owner.0 > number {
                    *owner = (number, name.clone());
                }
            }
        }
    }
    owners
}

/// The name of the program at this path, as Linux tells it.
pub fn name_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    // An update has replaced it while it runs.
    Some(name.trim_end_matches(" (deleted)").into())
}

fn name(folder: &Path) -> String {
    let path = fs::read_link(folder.join("exe")).ok();
    match path.as_deref().and_then(name_of) {
        Some(name) => name,
        None => {
            let name = fs::read_to_string(folder.join("comm")).unwrap_or_default();
            name.trim().into()
        }
    }
}
