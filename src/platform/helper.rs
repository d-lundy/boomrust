//! Starts this program again for one piece of work that needs much memory, or reads what others made.
//! Whatever happens there harms nobody else, and its memory is gone when it ends.

use std::{
    io::{self, Read},
    process::{ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::core::files;

/// Returns what it answered, or `None` if it took longer than that. Waits, so this is for threads.
pub fn ask(
    order: &str,
    longest: Duration,
    tell: impl FnOnce(&mut ChildStdin) -> io::Result<()>,
) -> Result<Option<Vec<u8>>, String> {
    let mut child = std::env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg(order)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        })
        .map_err(|error| files::reason(&error))?;
    let output = child.stdout.take();
    let (sender, answers) = mpsc::channel();
    thread::spawn(move || {
        let mut answer = Vec::new();
        if let Some(mut output) = output {
            let _ = output.read_to_end(&mut answer);
        }
        let _ = sender.send(answer);
    });
    // It reads everything before it answers. If it can't, there will be no answer.
    if let Some(mut input) = child.stdin.take() {
        let _ = tell(&mut input);
    }
    let answer = answers.recv_timeout(longest);
    // Usually it has ended already.
    let _ = child.kill();
    let _ = child.wait();
    Ok(answer.ok())
}

/// In the new process: if something goes wrong, there is no crash report. It could hold a part of the
/// screen, or what somebody copied.
pub fn end_quietly() {
    std::panic::set_hook(Box::new(|_| std::process::exit(1)));
}
