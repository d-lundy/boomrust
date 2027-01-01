//! Starts window processes and talks to them.
//!
//! Each window runs in a process of its own, because GPUI never gives back its memory.

use std::{
    io::{BufReader, BufWriter, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use super::events::run_soon;
use crate::core::{
    files,
    history::{Entry, Source},
    message::{self, FromWindow, History, ToWindow},
    picture::Picture,
    vault::Key,
};

/// Lets the taskbar process send messages to a window.
#[derive(Clone)]
pub struct WindowLink {
    pub id: u32,
    input: Arc<Mutex<ChildStdin>>,
    child: Arc<Mutex<Child>>,
    /// The newest list of each `Source`, until it is sent.
    history: Arc<Mutex<[Option<History>; 2]>>,
}

impl WindowLink {
    pub fn send(&self, message: &ToWindow) {
        // If the window is gone, there is nobody left to tell.
        if let Ok(mut input) = self.input.lock() {
            let _ = writeln!(input, "{}", message.to_line());
        }
    }

    /// Sends such a list. If an older one still waits, only this one arrives.
    pub fn send_history(&self, source: Source, key: Key, entries: Vec<Entry>) {
        if let Ok(mut waiting) = self.history.lock() {
            waiting[source as usize] = Some((key, entries));
        }
        let (input, history) = (self.input.clone(), self.history.clone());
        thread::spawn(move || {
            let Ok(input) = input.lock() else {
                return;
            };
            let newest = history
                .lock()
                .ok()
                .and_then(|mut waiting| waiting[source as usize].take());
            if let Some((key, entries)) = newest {
                let _ =
                    message::write_history(&mut BufWriter::new(&*input), source, &key, &entries);
            }
        });
    }

    pub fn send_picture(&self, picture: Picture) {
        let input = self.input.clone();
        let_come_forward(self.id);
        // The window reads as it goes, so this could block the taskbar icon.
        thread::spawn(move || {
            if let Ok(mut input) = input.lock() {
                let _ = message::write_picture(&mut *input, &picture);
            }
        });
    }
}

/// How long a window may take to close.
const PATIENCE: Duration = Duration::from_millis(1500);

impl WindowLink {
    /// Closes the window, whatever it is doing.
    pub fn end(&self) {
        self.send(&ToWindow::Close);
        let child = self.child.clone();
        thread::spawn(move || {
            thread::sleep(PATIENCE);
            // If someone else has it, they are waiting for its end already.
            if let Ok(mut child) = child.try_lock() {
                let _ = child.kill();
            }
        });
    }
}

/// Windows lets only the program in front put another window there.
pub fn let_come_forward(process: u32) {
    // SAFETY: a plain value.
    let _ = unsafe { AllowSetForegroundWindow(process) };
}

/// What the taskbar process does with news from a window. All of it runs on the main thread.
#[derive(Clone, Copy)]
pub struct Handler {
    pub message: fn(u32, FromWindow),
    /// The window wants this picture to stay on top.
    pub pin: fn(Picture),
    /// The process ended. `false` means that it crashed.
    pub closed: fn(u32, bool),
}

/// Starts this program again, with pipes to talk to it.
pub fn start(arguments: &[&str]) -> Result<Child, String> {
    std::env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .args(arguments)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        })
        .map_err(|error| files::reason(&error))
}

/// Starts `boomrust --window <kind>`.
pub fn open(kind: &str, handler: Handler) -> Result<WindowLink, String> {
    let mut child = start(&["--window", kind])?;
    let id = child.id();
    let_come_forward(id);
    let input = child.stdin.take().expect("the input is a pipe");
    let output = child.stdout.take().expect("the output is a pipe");
    let child = Arc::new(Mutex::new(child));
    let link = WindowLink {
        id,
        child: child.clone(),
        input: Arc::new(Mutex::new(input)),
        history: Arc::default(),
    };
    thread::spawn(move || listen(id, output, &child, handler));
    Ok(link)
}

fn listen(id: u32, output: ChildStdout, child: &Mutex<Child>, handler: Handler) {
    let mut output = BufReader::new(output);
    while let Some(line) = message::read_line(&mut output) {
        let news = FromWindow::from_line(&line);
        if news == Some(FromWindow::Pin) {
            // Without the whole picture, the next lines would be pixels.
            let Ok(Some(picture)) = message::read_picture(&mut output) else {
                break;
            };
            run_soon(move || (handler.pin)(picture));
        } else if let Some(news) = news {
            run_soon(move || (handler.message)(id, news));
        }
    }
    drop(output);
    let ended = child.lock().map(|mut child| child.wait());
    let well = matches!(ended, Ok(Ok(status)) if status.success());
    run_soon(move || (handler.closed)(id, well));
}
