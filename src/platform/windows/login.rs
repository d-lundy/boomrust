//! Starting at login: an entry in the user's part of the registry, which Task Manager also shows.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Here Task Manager and Settings write that the user turned an entry off.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// A copy of boomrust that tests started must not touch the user's own entry.
fn name() -> PCWSTR {
    match std::env::var_os("BOOMRUST_DATA") {
        Some(_) => w!("boomrust-test"),
        None => w!("boomrust"),
    }
}

fn program() -> Option<String> {
    let program = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", program.to_str()?))
}

/// Without the word at the end, boomrust would show its window.
fn command() -> Option<String> {
    Some(format!("{} --at-login", program()?))
}

fn entry() -> Option<String> {
    let mut text = [0u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: `text` is as long as `bytes` says.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            name(),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    let length = (bytes as usize / 2).saturating_sub(1).min(text.len());
    (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..length]))
}

fn is_turned_off() -> bool {
    let mut state = [0u8; 12];
    let mut bytes = state.len() as u32;
    // SAFETY: `state` is as long as `bytes` says.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            name(),
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    // An odd first byte means off.
    result == ERROR_SUCCESS && state[0] & 1 == 1
}

pub fn is_on() -> bool {
    // An entry for a copy in another folder is not this one. Version 0.1 wrote only the program.
    let is_this = |entry| entry == command() || entry == program();
    entry().is_some_and(|entry| is_this(Some(entry))) && !is_turned_off()
}

/// Brings an entry of version 0.1 up to date, so that the login opens no window.
pub fn renew() {
    if is_on() && entry() != command() {
        let _ = set(true);
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let refused = |error: WIN32_ERROR| match error {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        _ => Err("Windows did not accept the change.".to_string()),
    };
    if !on {
        // SAFETY: both names are constants.
        return refused(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, name()) });
    }
    let has_path = |program: &String| Path::new(program.trim_matches('"')).is_absolute();
    let program = program().filter(has_path);
    let command = program.and(command());
    let command = command.ok_or("boomrust has no usable path.")?;
    let wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is as long as it says, and ends with a zero.
    let result = unsafe {
        // What Task Manager wrote would keep it off.
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, name());
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            name(),
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            size_of_val(&wide[..]) as u32,
        )
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err("Windows did not accept the change.".into())
    }
}
