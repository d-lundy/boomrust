//! Brings requests from the command line to the copy of boomrust that is running.
//!
//! It listens on a socket in its own folder, which only the user can open.

use std::{
    io::{BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    thread,
    time::Duration,
};

use super::system;
use crate::core::{message, request::Request};

const ANSWER: &str = "ok";
/// Neither side may keep the other waiting.
const LONGEST_WAIT: Duration = Duration::from_secs(2);

/// Hands over every request, on a thread of its own. Call this only in the one copy that runs.
pub fn listen(run: fn(Request)) -> Result<(), String> {
    let path = system::request_socket();
    // It is still there if boomrust was ended the hard way.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|error| crate::core::files::reason(&error))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| crate::core::files::reason(&error))?;
    thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(request) = receive(stream) {
                    run(request);
                }
            }
        })
        .map_err(|error| crate::core::files::reason(&error))?;
    Ok(())
}

fn receive(mut stream: UnixStream) -> Option<Request> {
    stream.set_read_timeout(Some(LONGEST_WAIT)).ok()?;
    stream.set_write_timeout(Some(LONGEST_WAIT)).ok()?;
    let line = message::read_line(&mut BufReader::new(&stream))?;
    let request = Request::from_line(&line)?;
    let _ = writeln!(stream, "{ANSWER}");
    Some(request)
}

/// Returns false if boomrust is not running.
pub fn pass_on(request: &Request) -> Result<bool, String> {
    let Ok(mut stream) = UnixStream::connect(system::request_socket()) else {
        return Ok(false);
    };
    let failed = |_| "boomrust is running but does not answer.".to_string();
    stream
        .set_read_timeout(Some(LONGEST_WAIT))
        .map_err(failed)?;
    writeln!(stream, "{}", request.to_line()).map_err(failed)?;
    let mut answer = String::new();
    (&mut stream)
        .take(16)
        .read_to_string(&mut answer)
        .map_err(failed)?;
    if answer.trim_end() == ANSWER {
        Ok(true)
    } else {
        Err("boomrust is running but did not understand.".into())
    }
}

/// Gives a request to the running copy, or starts one.
pub fn send(request: &Request) -> Result<(), String> {
    if pass_on(request)? {
        return Ok(());
    }
    system::start_for(&request.to_line())
}
