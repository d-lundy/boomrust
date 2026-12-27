//! Text for the terminal. A Windows program with windows has none of its own, so it uses the one it
//! was started from.

use windows::{
    Win32::System::{
        Console::{ATTACH_PARENT_PROCESS, AttachConsole},
        LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
    },
    core::HRESULT,
};

/// Call this first. Libraries come only from the system's folder, never from the folder that
/// boomrust or a picture is in.
pub fn protect() {
    // SAFETY: a plain value. The link options in build.rs do the same for libraries that load
    // before this.
    let _: Result<(), HRESULT> =
        unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.map_err(|e| e.code());
}

/// Lets `println!` reach the terminal. Output that goes to a file or another program works without.
pub fn attach() {
    // SAFETY: a plain value. It fails if there is no terminal, and then nobody reads the text.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
