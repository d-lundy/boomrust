//! Gives a file another name, but never the name of another file.

use std::{io, path::Path};

use windows::{
    Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
    core::PCWSTR,
};

use super::system::wide;

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let [old, new] = [from, to].map(wide);
    // SAFETY: both texts end with a zero and outlive the call. Without a flag, it never replaces a file and never
    // copies one to another disk.
    let result = unsafe {
        MoveFileExW(
            PCWSTR(old.as_ptr()),
            PCWSTR(new.as_ptr()),
            MOVE_FILE_FLAGS::default(),
        )
    };
    result.map_err(|_| io::Error::last_os_error())
}
