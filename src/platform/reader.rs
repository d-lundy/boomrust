//! Reads the text or the QR codes in a part of the screen, in a process of its own. Its memory is gone
//! when it ends, and a picture that it can't cope with harms nobody else.

use std::{
    io::{BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::{
    core::{
        files, message,
        picture::Picture,
        reading::{self, Found},
    },
    platform,
};

/// The process: `boomrust --read`, or `--read-text` to leave out codes. It gets the picture and answers
/// with what is in it.
pub fn run(with_codes: bool) -> bool {
    // The library for QR codes gives up on some pictures. This ends the process without a crash report,
    // which could hold a part of the screen.
    std::panic::set_hook(Box::new(|_| std::process::exit(1)));
    let Ok(Some(picture)) = message::read_picture(&mut BufReader::new(std::io::stdin().lock()))
    else {
        return false;
    };
    let codes = if with_codes {
        platform::codes
    } else {
        |_: &Picture| Vec::new()
    };
    let answer = reading::read(&picture, codes, platform::recognize);
    let answer = reading::write_answer(&answer);
    std::io::stdout().write_all(answer.as_bytes()).is_ok()
}

/// Starts it. `done` runs on another thread.
pub fn read(picture: Picture, done: impl FnOnce(Result<Found, String>) + Send + 'static) {
    thread::spawn(move || done(ask(&picture)));
}

fn ask(picture: &Picture) -> Result<Found, String> {
    twice(|order| ask_once(order, picture))
}

/// If a picture was too much for the search for codes, its text can still be read.
fn twice(
    ask: impl Fn(&str) -> Result<Option<Result<Found, String>>, String>,
) -> Result<Found, String> {
    for order in ["--read", "--read-text"] {
        if let Some(answer) = ask(order)? {
            return answer;
        }
    }
    Err("The picture could not be read.".into())
}

/// Returns `None` if the process ended without an answer.
fn ask_once(order: &str, picture: &Picture) -> Result<Option<Result<Found, String>>, String> {
    /// The slowest engine needs some seconds for a whole display.
    const LONGEST: Duration = Duration::from_secs(60);
    let failed = |error: std::io::Error| files::reason(&error);
    let mut child = std::env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg(order)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        })
        .map_err(failed)?;
    let output = child.stdout.take();
    let (sender, answers) = mpsc::channel();
    thread::spawn(move || {
        let mut answer = Vec::new();
        if let Some(mut output) = output {
            let _ = output.read_to_end(&mut answer);
        }
        let _ = sender.send(String::from_utf8_lossy(&answer).into_owned());
    });
    // It reads everything before it answers. If it can't, there will be no answer.
    if let Some(mut input) = child.stdin.take() {
        let _ = message::write_picture(&mut input, picture);
    }
    let answer = answers.recv_timeout(LONGEST);
    // Usually it has ended already.
    let _ = child.kill();
    let _ = child.wait();
    let answer = answer.map_err(|_| "It took too long. Try a smaller area.")?;
    Ok(reading::read_answer(&answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_even_if_the_search_for_codes_fails() {
        let text = || Some(Ok(Found::Text("a".into())));
        assert_eq!(
            twice(|order| Ok((order == "--read-text").then(text).flatten())),
            text().unwrap()
        );
        assert!(twice(|_| Ok(None)).is_err());
        // After a long wait, nobody wants to wait again.
        let slow = |order: &str| match order {
            "--read" => Err("slow".into()),
            _ => Ok(text()),
        };
        assert_eq!(twice(slow), Err("slow".into()));
    }
}
