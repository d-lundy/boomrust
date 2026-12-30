//! Gives a file another name, but never the name of another file.

use std::{ffi::CString, io, os::unix::ffi::OsStrExt as _, path::Path};

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let [old, new] = [from, to].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (old, new) = (old?, new?);
    // The system looks and renames in one step, so nothing can come in between.
    #[cfg(target_os = "macos")]
    // SAFETY: both are texts that end with a zero, and outlive the call.
    let result = unsafe { libc::renamex_np(old.as_ptr(), new.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    // SAFETY: as above. The paths are from the root or from the present folder.
    let result = unsafe {
        let here = libc::AT_FDCWD;
        libc::renameat2(
            here,
            old.as_ptr(),
            here,
            new.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // Some disks, mostly in the network, can't do that in one step.
    let is_unknown = error.raw_os_error().is_some_and(|code| {
        [libc::EINVAL, libc::ENOSYS, libc::ENOTSUP, libc::EOPNOTSUPP].contains(&code)
    });
    if !is_unknown {
        return Err(error);
    }
    match to.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => std::fs::rename(from, to),
        Err(error) => Err(error),
    }
}
