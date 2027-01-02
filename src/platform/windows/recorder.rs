//! Records a part of a display to a file.
//!
//! The work happens in a process of its own, `boomrust --record`, because Windows keeps the
//! memory for videos until a process ends. Closing its input tells it to finish.

use std::{
    io::{BufReader, Write},
    path::Path,
    process::{Child, ChildStdin},
    sync::{Arc, Mutex},
    thread,
};

use super::{events::run_soon, link};
use crate::core::{message::read_line, recording::Recording};

/// What happened to a recording. Arrives on the main thread.
pub enum News {
    /// The first frame was recorded.
    Started,
    /// The file is finished. If something went wrong, this says what.
    Ended(Option<String>),
}

/// The number is the one that `start` got.
type Tell = fn(u32, News);

pub struct Recorder {
    input: Mutex<Option<ChildStdin>>,
    child: Arc<Mutex<Child>>,
}

impl Recorder {
    pub fn start(number: u32, what: &Recording, path: &Path, tell: Tell) -> Result<Self, String> {
        let path = path.to_str().ok_or("The recording has no usable path.")?;
        let mut child = link::start(&["--record", &to_line(what), path])?;
        let input = child.stdin.take();
        let output = child.stdout.take().ok_or("The recorder can't answer.")?;
        let child = Arc::new(Mutex::new(child));
        let ending = child.clone();
        thread::spawn(move || {
            let mut output = BufReader::new(output);
            let mut end = Some("The recorder stopped unexpectedly.".to_string());
            while let Some(line) = read_line(&mut output) {
                match line.split_once(' ').unwrap_or((&line, "")) {
                    ("started", _) => run_soon(move || tell(number, News::Started)),
                    ("ended", _) => end = None,
                    ("failed", reason) => end = Some(reason.replace('\t', "\n")),
                    _ => {}
                }
            }
            if let Ok(mut child) = ending.lock() {
                let _ = child.wait();
            }
            run_soon(move || tell(number, News::Ended(end)));
        });
        Ok(Self {
            input: Mutex::new(input),
            child,
        })
    }

    /// Windows finishes the file, and then the news arrives that the recording ended.
    pub fn stop(&self) {
        if let Ok(mut input) = self.input.lock() {
            input.take();
        }
    }

    /// For when the user logs out: Windows waits only a few seconds.
    pub fn stop_now(&self) {
        self.stop();
        if let Ok(mut child) = self.child.lock() {
            let _ = child.wait();
        }
    }
}

/// Letting go of a recorder never leaves a recording running.
impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn to_line(what: &Recording) -> String {
    let Recording {
        display,
        left,
        top,
        pixels: (width, height),
        sound,
        microphone,
        pointer,
        ..
    } = what;
    format!("{display} {left} {top} {width} {height} {sound} {microphone} {pointer}")
}

fn from_line(line: &str) -> Option<Recording> {
    let mut parts = line.split(' ');
    let mut number = || parts.next()?.parse::<u32>().ok();
    let (display, left, top) = (number()?, number()?, number()?);
    let pixels = (number()?, number()?);
    let mut answer = || parts.next()?.parse::<bool>().ok();
    let (sound, microphone, pointer) = (answer()?, answer()?, answer()?);
    parts.next().is_none().then_some(Recording {
        display,
        left: left.into(),
        top: top.into(),
        width: pixels.0.into(),
        height: pixels.1.into(),
        pixels,
        sound,
        microphone,
        pointer,
    })
}

/// The work of the other process. Runs until its input ends.
pub fn run(line: &str, path: &str) -> bool {
    let say = |text: &str| {
        let mut output = std::io::stdout();
        let _ = writeln!(output, "{text}");
        let _ = output.flush();
    };
    let result = from_line(line)
        .ok_or_else(|| "The recorder got a wrong order.".to_string())
        .and_then(|what| super::video::record(&what, Path::new(path), || say("started")));
    match &result {
        Ok(()) => say("ended"),
        // One line, as everything here.
        Err(reason) => say(&format!("failed {}", reason.replace(['\r', '\n'], "\t"))),
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::selection::PixelRect;

    #[test]
    fn an_order_arrives_as_it_was_given() {
        let area = PixelRect {
            x: 7,
            y: 0,
            width: 801,
            height: 600,
        };
        let what = Recording {
            sound: true,
            pointer: false,
            ..Recording::new(65537, area, 1.0)
        };
        assert_eq!(from_line(&to_line(&what)), Some(what));
        for wrong in [
            "",
            "1 2 3",
            "1 2 3 4 5 true maybe true",
            "1 2 3 4 5 true true true 6",
        ] {
            assert_eq!(from_line(wrong), None);
        }
    }
}
