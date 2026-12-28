//! The programs on this computer, as the Start menu shows them, and starting one.

use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::{
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
                SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
                ShellExecuteW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{PCWSTR, w},
};

use super::system::wide;
use crate::core::search::{self, Program};

/// A folder that Windows makes up. It has the programs of the Start menu and those from the Store.
const FOLDER: &str = r"shell:AppsFolder\";

/// Runs on a thread that does nothing else with COM.
pub fn list() -> Vec<Program> {
    // SAFETY: no pointers. It is undone below, but only if it worked.
    let has_com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let found = read().unwrap_or_default();
    if has_com {
        // SAFETY: nothing of COM is left, because `read` returns plain texts.
        unsafe { CoUninitialize() };
    }
    search::sorted(found)
}

fn read() -> windows::core::Result<Vec<Program>> {
    // SAFETY: all objects count their users.
    let all: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut programs = Vec::new();
    loop {
        let mut next = [None];
        let mut count = 0;
        // SAFETY: the buffer and the count live as long as the call.
        let result = unsafe { all.Next(&mut next, Some(&mut count)) };
        let [Some(item)] = next else {
            result?;
            return Ok(programs);
        };
        if let Some(name) = text(&item, SIGDN_NORMALDISPLAY)
            && let Some(place) = text(&item, SIGDN_PARENTRELATIVEPARSING)
        {
            programs.push(Program { name, place });
        }
    }
}

fn text(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: Windows returns a text with an end, which is freed once and not used after that.
    unsafe {
        let text = item.GetDisplayName(kind).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

pub fn start(program: &Program) -> Result<(), String> {
    /// Smaller numbers are errors.
    const WORKED: usize = 32;
    let place = wide(format!("{FOLDER}{}", program.place));
    // SAFETY: both texts end with a zero and live as long as the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(place.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize > WORKED {
        Ok(())
    } else {
        Err("Windows could not open it.".into())
    }
}
