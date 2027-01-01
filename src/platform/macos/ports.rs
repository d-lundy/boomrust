//! Which programs wait for others on which port. macOS tells it for the programs of this user.

use std::{ffi::c_void, net::IpAddr, ptr::null_mut};

#[path = "../unix/ports.rs"]
mod ending;

pub use ending::{end, end_named};

use crate::core::ports::{self, Open};

/// `struct socket_fdinfo` of `sys/proc_info.h`: how long it is, and where in it things are.
const SIZE: usize = 792;
const KIND: usize = 256;
const PORT: usize = 268;
const VERSION: usize = 288;
const ADDRESS: usize = 312;
const STATE: usize = 344;
/// What they are for a socket that listens.
const TCP: i32 = 2;
const LISTENS: i32 = 1;
const VERSION_4: u8 = 1;
const PROC_PIDFDSOCKETINFO: i32 = 3;
const PROX_FDTYPE_SOCKET: u32 = 2;

/// The numbers of all programs. It is empty if macOS does not say it.
pub fn processes() -> Vec<i32> {
    // SAFETY: without a buffer, it only counts.
    let count = unsafe { libc::proc_listallpids(null_mut(), 0) };
    // Some can start in between.
    let mut processes = vec![0i32; usize::try_from(count).unwrap_or(0) + 64];
    // SAFETY: the buffer is as long as said.
    let count = unsafe {
        let bytes = size_of_val(processes.as_slice()) as i32;
        libc::proc_listallpids(processes.as_mut_ptr().cast(), bytes)
    };
    processes.truncate(usize::try_from(count).unwrap_or(0));
    processes
}

pub fn list() -> Result<Vec<Open>, String> {
    let processes = processes();
    if processes.is_empty() {
        return Err("macOS did not say which programs run.".into());
    }
    let mut all = Vec::new();
    for process in processes {
        let mut found = of(process);
        if !found.is_empty() {
            let name = name(process);
            for open in &mut found {
                open.process = Some((process as u32, name.clone()));
            }
            all.append(&mut found);
        }
    }
    Ok(ports::sorted(all))
}

/// The ports of one program, still without its name.
fn of(process: i32) -> Vec<Open> {
    // SAFETY: without a buffer, it only counts. Of somebody else's programs, it says nothing.
    let wanted = unsafe { libc::proc_pidinfo(process, libc::PROC_PIDLISTFDS, 0, null_mut(), 0) };
    let one = size_of::<libc::proc_fdinfo>();
    let Ok(count) = usize::try_from(wanted).map(|bytes| bytes / one) else {
        return Vec::new();
    };
    let nothing = libc::proc_fdinfo {
        proc_fd: 0,
        proc_fdtype: 0,
    };
    let mut files = vec![nothing; count];
    // SAFETY: the buffer is as long as said.
    let got = unsafe {
        let to = files.as_mut_ptr().cast();
        libc::proc_pidinfo(process, libc::PROC_PIDLISTFDS, 0, to, (count * one) as i32)
    };
    files.truncate(usize::try_from(got).unwrap_or(0) / one);
    let sockets = files
        .iter()
        .filter(|file| file.proc_fdtype == PROX_FDTYPE_SOCKET);
    sockets
        .filter_map(|file| listening(process, file.proc_fd))
        .collect()
}

fn listening(process: i32, file: i32) -> Option<Open> {
    let mut data = [0u8; SIZE];
    // SAFETY: the buffer is as long as said.
    let got = unsafe {
        let to = data.as_mut_ptr().cast::<c_void>();
        libc::proc_pidfdinfo(process, file, PROC_PIDFDSOCKETINFO, to, SIZE as i32)
    };
    if got != SIZE as i32 {
        return None;
    }
    let number = |at: usize| {
        data[at..]
            .first_chunk()
            .map(|bytes| i32::from_ne_bytes(*bytes))
    };
    if number(KIND)? != TCP || number(STATE)? != LISTENS {
        return None;
    }
    // A short address is at the end of the room for a long one.
    let address = data[ADDRESS..].first_chunk::<16>()?;
    let address = if data[VERSION] & VERSION_4 != 0 && data[VERSION] & !VERSION_4 == 0 {
        IpAddr::from(*address.last_chunk::<4>()?)
    } else {
        IpAddr::from(*address)
    };
    Some(Open {
        port: u16::from_be_bytes(*data[PORT..].first_chunk()?),
        process: None,
        is_public: ports::is_public(address),
    })
}

pub fn name(process: i32) -> String {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as long as said.
    let length =
        unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = &path[..usize::try_from(length).unwrap_or(0)];
    let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
    String::from_utf8_lossy(name).into_owned()
}
