//! Moves a file to the Recycle Bin, where the user can get it back.

use std::path::Path;

use windows::{
    Win32::{
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FOFX_RECYCLEONDELETE,
            FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
        },
    },
    core::{Error, PCWSTR},
};

use super::system::wide;

pub fn move_there(path: &Path) -> Result<(), String> {
    // SAFETY: each call that worked is undone below.
    let has_com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let done = recycle(path);
    if has_com {
        // SAFETY: as above, and everything that `recycle` used is gone.
        unsafe { CoUninitialize() };
    }
    match done {
        Ok(true) => Ok(()),
        Ok(false) => Err("Windows left it where it is.".into()),
        Err(error) => Err(error.message()),
    }
}

fn recycle(path: &Path) -> Result<bool, Error> {
    let path = wide(path);
    // SAFETY: plain calls, and the text lives until the end.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
        let act: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // Some disks have no Recycle Bin, such as those of a server. There, Windows would delete the file for good,
        // so it has to ask first.
        act.SetOperationFlags(
            FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING,
        )?;
        act.DeleteItem(&item, None)?;
        act.PerformOperations()?;
        Ok(!act.GetAnyOperationsAborted()?.as_bool())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only there, because the file really lands in the Recycle Bin.
    #[test]
    fn a_file_goes_to_the_trash() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("boomrust test, old.txt");
        std::fs::write(&path, "test").unwrap();
        move_there(&path).unwrap();
        assert!(!path.exists());
        assert!(move_there(&path).is_err(), "it is gone already");
    }
}
