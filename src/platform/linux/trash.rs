//! Moves a file to the trash of the desktop, where the user can get it back.

use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt, path::Path};

use super::bus;
use crate::core::files;

const FAILED: &str = "The desktop could not do that.";

pub fn move_there(path: &Path) -> Result<(), String> {
    // The portal takes only files that this program may change. A link would be followed, so it is refused.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|error| files::reason(&error))?;
    let file = zbus::Fd::from(std::os::fd::OwnedFd::from(file));
    let answer = bus::portal("Trash", "TrashFile", &(file,)).map_err(|_| FAILED)?;
    match answer.body().deserialize::<u32>() {
        Ok(1) => Ok(()),
        _ => Err(FAILED.into()),
    }
}
