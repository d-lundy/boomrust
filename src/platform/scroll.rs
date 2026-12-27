//! `boomrust --scroll`: takes pictures of an area while the user scrolls in it, and puts them together.
//!
//! It is a process of its own, because long pictures need much memory. It says what happens one line at a
//! time. Closing its input tells it to finish, and then the whole picture follows.

use std::{
    io::{BufReader, Read, Write},
    process::{Child, ChildStdin},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use super::{helper, scrolled_area::Source};
use crate::core::{
    message::{self, read_line},
    picture::Picture,
    scroll::{Scroll, Step},
    shortcut::Shortcut,
};

/// Between two pictures. Shorter would only cost battery: people scroll less than an area in this time.
const PAUSE: Duration = Duration::from_millis(100);
/// How long a hint may cover the area at the beginning.
pub const HINT: Duration = Duration::from_secs(2);
/// Until a hint that has gone is really gone from the screen.
const GONE: Duration = Duration::from_millis(400);
/// So many pictures in a row may fit nowhere before the user hears about it. Something may just be moving.
const PATIENCE: u32 = 3;

pub const TOO_FAST: &str = "Too fast. Scroll back up a little.";

/// What the user has to do. The shortcut that captures also finishes.
pub fn hint(shortcut: Option<Shortcut>) -> String {
    match shortcut {
        Some(shortcut) => format!("Scroll down slowly. {shortcut} finishes."),
        None => "Scroll down slowly. Finish in the menu.".into(),
    }
}

/// What happens. Arrives on a thread of its own.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The first picture is there.
    Started,
    /// The user went too far at once, and has to go back a little.
    Lost,
    /// It fits again.
    Found,
    /// Nothing more fits into one picture.
    Full,
    /// `None` if the user decided against it when the desktop asked.
    Ended(Result<Option<Picture>, String>),
}

/// Letting go of it never leaves one running.
pub struct Scroller {
    input: Option<ChildStdin>,
}

impl Scroller {
    /// `line` says which area, as `Source::open` reads it. With `is_covered`, hints lie on it.
    pub fn start(
        line: &str,
        is_covered: bool,
        tell: impl Fn(News) + Send + 'static,
    ) -> Result<Self, String> {
        let order = if is_covered { "covered" } else { "free" };
        let mut child = helper::start(&["--scroll", order, line])?;
        let input = child.stdin.take();
        thread::spawn(move || {
            let end = listen(&mut child, &tell);
            let _ = child.wait();
            tell(News::Ended(end));
        });
        Ok(Self { input })
    }

    /// The picture follows as the last news.
    pub fn finish(&mut self) {
        self.input = None;
    }
}

fn listen(child: &mut Child, tell: &impl Fn(News)) -> Result<Option<Picture>, String> {
    let stopped = || "It stopped unexpectedly.".to_string();
    let mut output = BufReader::new(child.stdout.take().ok_or_else(stopped)?);
    while let Some(line) = read_line(&mut output) {
        match line.split_once(' ').unwrap_or((&line, "")) {
            ("started", _) => tell(News::Started),
            ("lost", _) => tell(News::Lost),
            ("found", _) => tell(News::Found),
            ("full", _) => tell(News::Full),
            ("cancelled", _) => return Ok(None),
            ("ended", _) => return message::read_picture(&mut output),
            ("failed", reason) => return Err(reason.replace('\t', "\n")),
            _ => {}
        }
    }
    Err(stopped())
}

// The other process

fn say(text: &str) {
    let mut output = std::io::stdout();
    let _ = writeln!(output, "{text}");
    let _ = output.flush();
}

/// Runs until its input ends.
pub fn run(order: &str, line: &str) -> bool {
    // A crash report could hold a part of the screen.
    helper::end_quietly();
    let (sender, end) = mpsc::channel();
    let is_open = Arc::new(AtomicBool::new(false));
    let was_open = is_open.clone();
    thread::spawn(move || {
        let _ = std::io::stdin().lock().read_to_end(&mut Vec::new());
        if !was_open.load(Ordering::SeqCst) {
            // The desktop may still be asking. Its dialog closes with the process.
            say("cancelled");
            std::process::exit(0);
        }
        let _ = sender.send(());
    });
    let mut source = match Source::open(line) {
        Ok(Some(source)) => source,
        Ok(None) => {
            say("cancelled");
            return true;
        }
        Err(reason) => return fail(&reason),
    };
    is_open.store(true, Ordering::SeqCst);
    match put_together(move || source.picture(), &end, order == "covered", say) {
        Ok(picture) => {
            say("ended");
            message::write_picture(&mut std::io::stdout().lock(), &picture).is_ok()
        }
        Err(reason) => fail(&reason),
    }
}

fn fail(reason: &str) -> bool {
    // One line, as everything here.
    say(&format!("failed {}", reason.replace(['\r', '\n'], "\t")));
    false
}

fn put_together(
    mut take: impl FnMut() -> Result<Picture, String>,
    end: &Receiver<()>,
    is_covered: bool,
    say: impl Fn(&str),
) -> Result<Picture, String> {
    let is_over = |wait| !matches!(end.recv_timeout(wait), Err(RecvTimeoutError::Timeout));
    let mut scroll = Scroll::new(take()?);
    say("started");
    if is_covered && is_over(HINT + GONE) {
        return scroll.finish();
    }
    let mut misses = 0;
    loop {
        let start = Instant::now();
        // One failure, as when a display goes to sleep, does not cost what is there already.
        let Ok(picture) = take() else { break };
        if misses >= PATIENCE {
            // The hint may be in this picture, so it only tells that the place is right.
            if scroll.fits(&picture) {
                misses = 0;
                say("found");
                if is_covered && is_over(GONE) {
                    break;
                }
            }
        } else {
            match scroll.add(&picture) {
                Step::Lost => {
                    misses += 1;
                    if misses == PATIENCE {
                        say("lost");
                    }
                }
                Step::Full => {
                    say("full");
                    break;
                }
                Step::Same | Step::Longer => misses = 0,
            }
        }
        if is_over(PAUSE.saturating_sub(start.elapsed())) {
            break;
        }
    }
    scroll.finish()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A part of a page on which every row is different.
    fn at(place: u32) -> Picture {
        let mut rgba = Vec::new();
        for y in place..place + 60 {
            for x in 0..64u32 {
                let ink = (y * 31 + x).wrapping_mul(2_654_435_761) >> 24;
                rgba.extend([ink as u8, 0, 0, 255]);
            }
        }
        Picture::new(64, 60, rgba).unwrap()
    }

    /// What it says and how high the picture is, if the area shows these places one after the other.
    fn scrolled(places: &[u32], is_covered: bool) -> (Vec<String>, u32) {
        let (sender, end) = mpsc::channel();
        let said = RefCell::new(Vec::new());
        let mut places = places.iter();
        let take = || {
            let place = places.next().ok_or("over")?;
            if places.len() == 0 {
                let _ = sender.send(());
            }
            Ok(at(*place))
        };
        let say = |text: &str| said.borrow_mut().push(text.to_string());
        let picture = put_together(take, &end, is_covered, say).unwrap();
        (said.into_inner(), picture.size().1)
    }

    #[test]
    fn it_ends_with_everything_so_far() {
        assert_eq!(scrolled(&[0], true), (vec!["started".into()], 60));
        assert_eq!(scrolled(&[0, 20, 50], false).1, 110);
    }

    #[test]
    fn the_user_hears_when_it_was_too_fast() {
        let (said, height) = scrolled(&[0, 500, 500, 500, 500, 20, 40], false);
        assert_eq!(said, ["started", "lost", "found"]);
        assert_eq!(height, 100);
        // A short jump is not worth a hint.
        let (said, height) = scrolled(&[0, 500, 500, 30], false);
        assert_eq!((said.len(), height), (1, 90));
    }

    #[test]
    fn nothing_without_a_first_picture() {
        let (_sender, end) = mpsc::channel();
        assert!(put_together(|| Err("no".into()), &end, false, |_| ()).is_err());
    }
}
