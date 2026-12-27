//! The clipboard of desktops that have `data-control`, which works without a window. GNOME has none of
//! that, but passes on what is copied through its X11 support.

use std::{
    fs::File,
    io::Read,
    os::fd::{AsFd, OwnedFd},
    time::Duration,
};

use crate::{
    core::{clip::Clip, files},
    platform::linux::clipboard::{Get, Offer},
};

mod ext;
mod wlr;

/// Hands over the bytes until something else is copied. `ready` runs once others can ask.
/// `None` if this desktop has no such clipboard.
pub fn serve(offers: &[Offer], ready: impl Fn()) -> Option<Result<(), String>> {
    ext::serve(offers, &ready).or_else(|| wlr::serve(offers, &ready))
}

/// What is copied, in the first of these formats that there is. The outer `None` means that this
/// desktop has no such clipboard.
pub fn read(kinds: &[&str]) -> Option<Result<Option<Vec<u8>>, String>> {
    ext::read(kinds).or_else(|| wlr::read(kinds))
}

/// Lets `choose` take what it wants. All of it belongs to one copy, even if something else is copied
/// meanwhile. `None` if this desktop has no such clipboard.
pub fn copied(choose: impl Fn(&[String], &mut Get) -> Clip) -> Option<Clip> {
    ext::copied(&choose).or_else(|| wlr::copied(&choose))
}

/// Whether this desktop tells a program without a window what is copied.
pub fn exists() -> bool {
    ext::exists() || wlr::exists()
}

/// Calls `work` each time something is copied, until the other end of `stop` is closed. Tells `ready`
/// whether it listens.
pub fn watch(stop: &impl AsFd, ready: impl FnOnce(bool), work: impl Fn()) {
    match ext::exists() {
        true => ext::watch(stop, ready, work),
        false => wlr::watch(stop, ready, work),
    }
}

/// Reads until the end, but does not wait for a program that hangs.
fn all_of(from: OwnedFd) -> Result<Vec<u8>, String> {
    const LONGEST_WAIT: Duration = Duration::from_secs(3);
    /// More than any picture that boomrust can open.
    const MOST: usize = 1 << 30;
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 * 1024];
    let mut file = File::from(from);
    loop {
        use std::os::fd::AsRawFd;
        let mut wait = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: this is one valid entry, and the file is open.
        if unsafe { libc::poll(&mut wait, 1, LONGEST_WAIT.as_millis() as i32) } <= 0 {
            return Err("The program that copied this does not answer.".into());
        }
        match file.read(&mut part) {
            Ok(0) => return Ok(bytes),
            Ok(count) => bytes.extend_from_slice(&part[..count]),
            Err(error) => return Err(files::reason(&error)),
        }
        if bytes.len() > MOST {
            return Err("What is copied is too large.".into());
        }
    }
}
