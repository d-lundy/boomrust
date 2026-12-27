//! Runs the installer of a downloaded update. By then `core::update` has checked that it is ours.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use crate::core::{files, update::Version};

/// Whether this copy of boomrust can update itself. Else the user gets the new one from its page.
/// Only the installer leaves an uninstaller next to the program.
pub fn is_possible() -> bool {
    std::env::current_exe().is_ok_and(|program| program.with_file_name("unins000.exe").is_file())
}

pub fn prepare(download: &Path, _: Version) -> Result<PathBuf, String> {
    Ok(download.to_owned())
}

/// The installer asks boomrust to quit, waits for that, and starts the new one. If it can't start,
/// this one goes on. `boomrust.iss` has the other half.
pub fn put_in_place(ready: &Path, _: fn()) -> Result<(), String> {
    Command::new(ready)
        .args(["/SILENT", "/NORESTART"])
        .spawn()
        .map(drop)
        .map_err(|error| format!("The update could not start: {}", files::reason(&error)))
}
