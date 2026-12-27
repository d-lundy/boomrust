//! Brings requests from the command line to the copy of boomrust that is running.
//!
//! It listens on a named pipe that only the user can open, and only on this computer.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    process::Command,
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{
            ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
            GENERIC_WRITE, HANDLE,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
            OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION,
            SECURITY_SQOS_PRESENT, WriteFile,
        },
        System::{
            IO::{CancelIo, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe,
                GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
            },
            Threading::{CreateEventW, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{Error, HRESULT, PCWSTR},
};

use super::{
    link::let_come_forward,
    system::{self, Owned, Private, reason, wide},
};
use crate::core::{files, request::Request};

const ANSWER: &[u8] = b"ok\n";
/// Neither side may keep the other waiting.
const LONGEST_WAIT: u32 = 2000;
const LONGEST_LINE: usize = 16 * 1024;

/// Each user and each folder with settings has its own.
fn pipe_name() -> Result<Vec<u16>, String> {
    let mut folder = DefaultHasher::new();
    let path = system::data_folder().to_string_lossy().to_lowercase();
    path.hash(&mut folder);
    let (user, folder) = (system::user_id()?, folder.finish());
    Ok(wide(format!(r"\\.\pipe\boomrust-{user}-{folder:016x}")))
}

/// Hands over every request, on a thread of its own. Call this only in the one copy that runs.
pub fn listen(run: fn(Request)) -> Result<(), String> {
    serve(make(&pipe_name()?)?, run)
}

fn make(name: &[u16]) -> Result<Pipe, String> {
    let private = Private::new()?;
    // SAFETY: the name ends with a zero, and the attributes are valid during the call. If another
    // program already has a pipe with this name, this fails.
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            64,
            LONGEST_LINE as u32,
            0,
            Some(private.attributes()),
        )
    };
    if pipe.is_invalid() {
        return Err(reason(&Error::from_thread()));
    }
    Pipe::new(pipe)
}

fn serve(pipe: Pipe, run: fn(Request)) -> Result<(), String> {
    thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let mut failed = 0;
            loop {
                match pipe.connect() {
                    Ok(()) => {
                        failed = 0;
                        if let Some(request) = receive(&pipe) {
                            run(request);
                        }
                    }
                    // Whoever it was is gone again. The next one may come at once.
                    Err(error) if error.code() == HRESULT::from(ERROR_NO_DATA) => failed = 0,
                    // This should not happen. Waits longer each time, up to half a minute.
                    Err(_) => {
                        thread::sleep(Duration::from_millis(50 << failed));
                        failed = (failed + 1).min(9);
                    }
                }
                // SAFETY: the pipe is open.
                let _ = unsafe { DisconnectNamedPipe(pipe.pipe.0) };
            }
        })
        .map_err(|error| files::reason(&error))?;
    Ok(())
}

fn receive(pipe: &Pipe) -> Option<Request> {
    let line = pipe.read_line()?;
    let request = Request::from_line(&line)?;
    pipe.write(ANSWER).ok()?;
    // The other side closes first. Else the answer could get lost.
    let _ = pipe.read(&mut [0; 1]);
    Some(request)
}

/// A pipe on which nothing takes longer than `LONGEST_WAIT`.
struct Pipe {
    pipe: Owned,
    done: Owned,
}

impl Pipe {
    fn new(pipe: HANDLE) -> Result<Self, String> {
        let pipe = Owned(pipe);
        // SAFETY: plain values.
        let done = unsafe { CreateEventW(None, true, false, None) };
        let done = Owned(done.map_err(|error| reason(&error))?);
        Ok(Self { pipe, done })
    }

    /// Starts something and waits for it.
    fn wait(
        &self,
        longest: u32,
        start: impl FnOnce(&mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> windows::core::Result<usize> {
        let mut state = OVERLAPPED {
            hEvent: self.done.0,
            ..Default::default()
        };
        if let Err(error) = start(&mut state)
            && error.code() != HRESULT::from(ERROR_IO_PENDING)
        {
            return Err(error);
        }
        let mut bytes = 0;
        // SAFETY: `state` stays until Windows is done with it: after a failure, the work is ended
        // and waited for.
        unsafe {
            GetOverlappedResultEx(self.pipe.0, &state, &mut bytes, longest, false).inspect_err(
                |_| {
                    let _ = CancelIo(self.pipe.0);
                    let _ = GetOverlappedResult(self.pipe.0, &state, &mut 0, true);
                },
            )?;
        }
        Ok(bytes as usize)
    }

    /// Waits until somebody opens the pipe.
    fn connect(&self) -> windows::core::Result<()> {
        // SAFETY: the pipe is open, and `state` lives until the end of the wait.
        let result = self.wait(INFINITE, |state| unsafe {
            ConnectNamedPipe(self.pipe.0, Some(state))
        });
        match result {
            // Somebody was faster than this call.
            Err(error) if error.code() == HRESULT::from(ERROR_PIPE_CONNECTED) => Ok(()),
            result => result.map(drop),
        }
    }

    fn read(&self, into: &mut [u8]) -> windows::core::Result<usize> {
        // SAFETY: `into` and `state` live until the end of the wait.
        self.wait(LONGEST_WAIT, |state| unsafe {
            ReadFile(self.pipe.0, Some(into), None, Some(state))
        })
    }

    fn write(&self, bytes: &[u8]) -> windows::core::Result<usize> {
        // SAFETY: as in `read`.
        self.wait(LONGEST_WAIT, |state| unsafe {
            WriteFile(self.pipe.0, Some(bytes), None, Some(state))
        })
    }

    /// `None` if it does not end in time, or is too long.
    fn read_line(&self) -> Option<String> {
        let mut line = Vec::new();
        let mut part = [0; 1024];
        while line.len() < LONGEST_LINE {
            let count = self.read(&mut part).ok().filter(|count| *count > 0)?;
            line.extend_from_slice(&part[..count]);
            if line.last() == Some(&b'\n') {
                line.pop();
                return String::from_utf8(line).ok();
            }
        }
        None
    }
}

fn open_pipe(name: &[u16]) -> Result<Option<Pipe>, String> {
    // SAFETY: the name ends with a zero. The other side may only find out who this is.
    let open = || unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
    };
    let mut pipe = open();
    if let Err(error) = &pipe
        && error.code() == HRESULT::from(ERROR_PIPE_BUSY)
    {
        // Another request is just being handed over.
        // SAFETY: as above.
        let _ = unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), LONGEST_WAIT) };
        pipe = open();
        if pipe.is_err() {
            return Err("boomrust is running but does not answer.".into());
        }
    }
    match pipe {
        Ok(pipe) => Pipe::new(pipe).map(Some),
        Err(_) => Ok(None),
    }
}

/// The process on the other side, if it belongs to the same user.
fn server(pipe: &Pipe) -> Option<u32> {
    let mut process = 0;
    // SAFETY: the pipe is open, and the process handle is closed at the end.
    let user = unsafe {
        GetNamedPipeServerProcessId(pipe.pipe.0, &mut process).ok()?;
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        system::user_of(Owned(handle).0).ok()?
    };
    (user == system::user_id().ok()?).then_some(process)
}

/// Returns false if boomrust is not running.
pub fn pass_on(request: &Request) -> Result<bool, String> {
    let Some(pipe) = open_pipe(&pipe_name()?)? else {
        return Ok(false);
    };
    let Some(process) = server(&pipe) else {
        return Err("Another program uses boomrust's name, so nothing was sent to it.".into());
    };
    let_come_forward(process);
    let failed = |_| "boomrust is running but does not answer.".to_string();
    pipe.write(format!("{}\n", request.to_line()).as_bytes())
        .map_err(failed)?;
    let mut answer = [0; 16];
    let count = pipe.read(&mut answer).map_err(failed)?;
    if &answer[..count] == ANSWER {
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
    std::env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .args(["--request", &request.to_line()])
                .spawn()
        })
        .map(|child| let_come_forward(child.id()))
        .map_err(|error| files::reason(&error))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Programs that only look at the pipe must not end the command line.
    #[test]
    fn a_program_that_hangs_up_does_no_harm() {
        static HEARD: AtomicUsize = AtomicUsize::new(0);
        let name = wide(format!(r"\\.\pipe\boomrust-test-{}", std::process::id()));
        let pipe = make(&name).unwrap();
        // Before anybody listens.
        drop(open_pipe(&name).unwrap().expect("the pipe is there"));
        serve(pipe, |_| {
            HEARD.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        for count in 1..20 {
            let ask = || {
                let pipe = open_pipe(&name).ok()??;
                let line = format!("{}\n", Request::Settings.to_line());
                pipe.write(line.as_bytes()).ok()?;
                let mut answer = [0; 16];
                let length = pipe.read(&mut answer).ok()?;
                Some(answer[..length].to_vec())
            };
            // One that hung up may still be in the way for a moment.
            let answer = (0..50).find_map(|_| {
                ask().or_else(|| {
                    thread::sleep(Duration::from_millis(20));
                    None
                })
            });
            assert_eq!(answer.as_deref(), Some(ANSWER), "request {count}");
            drop(open_pipe(&name));
        }
        assert_eq!(HEARD.load(Ordering::Relaxed), 19);
    }
}
