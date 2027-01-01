//! Ends programs.

use std::io::Error;

use crate::core::{files::reason, ports::Open};

/// Ends the program that has this port. Unless it has to be `at_once`, it is only asked, so that it can still
/// save something.
pub fn end(open: &Open, at_once: bool) -> Result<(), String> {
    const GONE: &str = "It no longer has this port.";
    // Its number can belong to another program by now.
    if !super::list()?.contains(open) {
        return Err(GONE.into());
    }
    let (number, _) = open.process.as_ref().ok_or(GONE)?;
    end_process(*number, at_once)
}

fn end_process(number: u32, at_once: bool) -> Result<(), String> {
    // Zero and below would mean several programs at once.
    let number = i32::try_from(number).ok().filter(|number| *number > 1);
    let number = number.ok_or("This program can't be ended.")?;
    let signal = if at_once {
        libc::SIGKILL
    } else {
        libc::SIGTERM
    };
    // SAFETY: a plain call.
    if unsafe { libc::kill(number, signal) } == 0 {
        return Ok(());
    }
    match Error::last_os_error() {
        gone if gone.raw_os_error() == Some(libc::ESRCH) => Ok(()),
        error => Err(reason(&error)),
    }
}

/// The same for a program that `look` has found with this number and name.
pub fn end_named(number: u32, _: &str, at_once: bool) -> Result<(), String> {
    end_process(number, at_once)
}
