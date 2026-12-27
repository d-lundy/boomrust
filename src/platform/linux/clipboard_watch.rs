//! Hears from the desktop that something was copied.

use std::{
    io::PipeWriter,
    os::fd::{AsFd, AsRawFd},
    sync::{OnceLock, mpsc},
    thread,
};

use super::{events::on_main_thread, system, wayland::selection as wayland, x11::selection as x11};

pub struct Watch {
    /// The thread ends when this is closed.
    _stop: PipeWriter,
}

impl Watch {
    pub fn new(work: fn()) -> Result<Self, String> {
        if let Some(problem) = problem() {
            return Err(problem.into());
        }
        let (stop, writer) = std::io::pipe().map_err(|error| crate::core::files::reason(&error))?;
        let (sender, is_ready) = mpsc::channel();
        thread::spawn(move || {
            let ready = |listens| {
                let _ = sender.send(listens);
            };
            let work = || on_main_thread(work);
            match system::has_wayland() {
                true => wayland::watch(&stop, ready, work),
                false => x11::watch(&stop, ready, work),
            }
        });
        match is_ready.recv() {
            Ok(true) => Ok(Self { _stop: writer }),
            _ => Err("The desktop does not tell when something is copied.".into()),
        }
    }
}

/// Waits until there is something to read from the first one. `false` once the other one is closed.
pub fn wait_for_either(from: &impl AsFd, stop: &impl AsFd) -> bool {
    let entry = |fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let mut wait = [from.as_fd(), stop.as_fd()].map(|fd| entry(fd.as_raw_fd()));
    // SAFETY: these are two valid entries, and both files are open.
    unsafe { libc::poll(wait.as_mut_ptr(), 2, -1) };
    wait[1].revents == 0
}

/// Why this can't work here at all. GNOME on Wayland tells only the window that is being used.
pub fn problem() -> Option<&'static str> {
    static PROBLEM: OnceLock<Option<&str>> = OnceLock::new();
    *PROBLEM.get_or_init(|| {
        (system::has_wayland() && !wayland::exists())
            .then_some("Not possible here: this desktop lets no program see what others copy")
    })
}

/// What the user has to allow first.
pub fn advice() -> Option<&'static str> {
    None
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn waiting_ends_with_news_or_when_nobody_wants_it_any_more() {
        let (news, mut teller) = std::io::pipe().unwrap();
        let (stop, writer) = std::io::pipe().unwrap();
        teller.write_all(b"x").unwrap();
        assert!(wait_for_either(&news, &stop));
        drop(writer);
        assert!(!wait_for_either(&news, &stop));
    }
}
