//! Ends a program that has a port open.

use crate::core::ports::Open;

/// Asks it to end, so it can still save something.
pub fn end(open: &Open) -> Result<(), String> {
    const GONE: &str = "It no longer has this port.";
    // Its number can belong to another program by now.
    if !super::list()?.contains(open) {
        return Err(GONE.into());
    }
    let number = open.process.as_ref().map(|(number, _)| *number);
    let number = number.and_then(|number| i32::try_from(number).ok());
    // Zero and below would mean several programs at once.
    let number = number.filter(|number| *number > 1).ok_or(GONE)?;
    // SAFETY: a plain call.
    if unsafe { libc::kill(number, libc::SIGTERM) } == 0 {
        Ok(())
    } else {
        Err(crate::core::files::reason(&std::io::Error::last_os_error()))
    }
}
