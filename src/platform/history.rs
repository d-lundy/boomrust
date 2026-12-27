//! The clipboard history, in the tray process. The same on every system, apart from `clipboard_watch`
//! and `clipboard`.
//!
//! This process never looks at what was copied. A short helper reads it, and answers with an entry for
//! the list, so that a huge picture or a program that hangs can't get in the way here.

use std::{
    cell::RefCell,
    fs,
    io::{Read, Write},
    path::PathBuf,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::{
    clipboard,
    clipboard_watch::{self, Watch},
    helper,
    stay_awake::call_at,
    system, timing,
};
use crate::core::{
    clip::Clip,
    history::{self, Content, Entry, Gone, History},
    message::Act,
    settings::Settings,
    vault::{self, Key},
};

/// What this needs from the app. Everything runs on the main thread.
#[derive(Clone, Copy)]
pub struct Host {
    /// Can be called from any thread.
    pub run_soon: fn(Box<dyn FnOnce() + Send>),
    /// An open window needs the new list.
    pub changed: fn(),
    pub failed: fn(String),
}

struct Running {
    history: History,
    key: Key,
    _watch: Watch,
    is_reading: bool,
    /// Something else was copied meanwhile.
    again: bool,
    /// When somebody looks for entries that are too old.
    timer: Option<u64>,
    /// Tells it apart from earlier ones, whose helpers and timers may still come.
    number: u32,
}

struct State {
    host: Host,
    running: Option<Running>,
    /// Why it does not run, although the user wants it.
    problem: Option<String>,
    /// How many there were.
    count: u32,
    /// The number of the last entry. No file ever gets the name of an old one.
    last_id: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

fn with_running<R>(f: impl FnOnce(&mut Running) -> R) -> Option<R> {
    with(|state| state.running.as_mut().map(f)).flatten()
}

pub fn folder() -> PathBuf {
    system::data_folder().join("clipboard")
}

fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.unwrap_or_default().as_secs()
}

/// Call this only in the one process with the icon.
pub fn start(host: Host) {
    // Nobody can read what a crash left behind, but it needs space.
    forget_files();
    STATE.set(Some(State {
        host,
        running: None,
        problem: None,
        count: 0,
        last_id: 0,
    }));
}

/// Does what the settings say. While the tool is off, nothing looks and nothing is kept.
pub fn follow(settings: &Settings) {
    if !settings.clipboard_history {
        with(|state| state.problem = None);
        return end();
    }
    let limits = settings.history_limits();
    if let Some(gone) = with_running(|running| running.history.set_limits(limits, now())) {
        return after_change(gone);
    }
    // The user may have turned it on in another desktop. Then a message at each start would only be in
    // the way, and Settings and the tool itself say why.
    if let Some(problem) = clipboard_watch::problem() {
        with(|state| state.problem = Some(problem.into()));
        return tell();
    }
    let begun = with(|state| {
        let begin = || {
            fs::create_dir_all(folder()).map_err(|error| crate::core::files::reason(&error))?;
            Ok((Key::new()?, Watch::new(copied)?))
        };
        let (key, watch) = begin().map_err(|reason: String| (state.host, reason))?;
        state.count += 1;
        state.problem = None;
        state.running = Some(Running {
            history: History::new(limits, state.last_id),
            key,
            _watch: watch,
            is_reading: false,
            again: false,
            timer: None,
            number: state.count,
        });
        Ok(())
    });
    if let Some(Err((host, reason))) = begun {
        with(|state| state.problem = Some(reason.clone()));
        (host.failed)(reason);
    }
    tell();
}

/// Forgets everything, also when boomrust quits.
pub fn end() {
    let ended = with(|state| {
        let running = state.running.take()?;
        state.last_id = running.history.last_id();
        Some(state.host)
    });
    if let Some(Some(host)) = ended {
        forget_files();
        tell();
        (host.changed)();
    }
}

/// For tests.
fn tell() {
    let counts = with_running(|running| {
        let entries = running.history.entries();
        let is_picture = |entry: &&Entry| matches!(entry.content, Content::Picture(_));
        (entries.len(), entries.iter().filter(is_picture).count())
    });
    let (entries, pictures) = counts.unwrap_or_default();
    timing::tell_history(entries, pictures);
}

fn forget_files() {
    let _ = fs::remove_dir_all(folder());
}

/// Whether a restart would lose something.
pub fn has_entries() -> bool {
    with_running(|running| !running.history.entries().is_empty()) == Some(true)
}

/// Why there is no list to show.
pub fn problem() -> Option<String> {
    with(|state| state.problem.clone()).flatten()
}

/// For a window: the key for the pictures, and the list.
pub fn list() -> Option<(Key, Vec<Entry>)> {
    with_running(|running| (running.key.clone(), running.history.entries().to_vec()))
}

/// Returns why something could not be done.
pub fn act(act: Act) -> Option<String> {
    let mut refused = None;
    let gone = with_running(|running| {
        let history = &mut running.history;
        match act {
            Act::Pin(id) => {
                if !history.pin(id, true) {
                    refused = Some(
                        "Pinned entries already use half of the room. Unpin another one first."
                            .into(),
                    );
                }
                Gone::new()
            }
            Act::Unpin(id) => {
                history.pin(id, false);
                // It may be too old by now.
                history.tidy(now())
            }
            Act::Remove(id) => history.remove(id),
            Act::Clear => history.clear(),
        }
    });
    if let Some(gone) = gone {
        after_change(gone);
    }
    refused
}

fn after_change(gone: Gone) {
    let folder = folder();
    for id in gone {
        vault::remove(&folder, id);
    }
    wait_for_end();
    tell();
    if let Some(host) = with(|state| state.host) {
        (host.changed)();
    }
}

/// Entries are too old at a known time, so nothing has to look before that.
fn wait_for_end() {
    let wait = with_running(|running| {
        let end = running.history.next_end()?;
        // An earlier timer waits again when it finds nothing to do.
        if running.timer.is_some_and(|timer| timer <= end) {
            return None;
        }
        running.timer = Some(end);
        Some((end, running.number))
    });
    if let Some(Some((end, number))) = wait {
        call_at(UNIX_EPOCH + Duration::from_secs(end + 1), move || {
            time_came(number, end)
        });
    }
}

fn time_came(number: u32, end: u64) {
    let gone = with_running(|running| {
        if running.number != number || running.timer != Some(end) {
            return None;
        }
        running.timer = None;
        Some(running.history.tidy(now()))
    });
    if let Some(Some(gone)) = gone {
        after_change(gone);
    }
}

/// Something was copied somewhere.
fn copied() {
    let job = with(|state| {
        let running = state.running.as_mut()?;
        if running.is_reading {
            running.again = true;
            return None;
        }
        running.is_reading = true;
        let id = running.history.next_id();
        Some((state.host, running.key.clone(), id, running.number))
    });
    if let Some(Some((host, key, id, number))) = job {
        thread::spawn(move || {
            let content = ask(&key, id);
            (host.run_soon)(Box::new(move || arrived(number, id, content)));
        });
    }
}

fn arrived(number: u32, id: u64, content: Option<Content>) {
    let mut again = false;
    let gone = with_running(|running| {
        if running.number != number {
            return None;
        }
        running.is_reading = false;
        again = std::mem::take(&mut running.again);
        let history = &mut running.history;
        match content {
            Some(Content::Text(text, look)) => Some(history.add_text(&text, look, now())),
            Some(Content::Picture(kept)) => Some(history.add_picture(id, kept, now())),
            None => None,
        }
    });
    match gone {
        Some(Some(gone)) => after_change(gone),
        // There can be files if the helper was too slow, or if the tool was turned off meanwhile.
        _ => vault::remove(&folder(), id),
    }
    if again {
        copied();
    }
}

fn ask(key: &Key, id: u64) -> Option<Content> {
    /// The largest pictures need some seconds.
    const LONGEST: Duration = Duration::from_secs(30);
    let answer = helper::ask("--keep-copy", LONGEST, |input| {
        input.write_all(key.bytes())?;
        input.write_all(&id.to_le_bytes())
    });
    let entries = history::read(&mut answer.ok()??.as_slice())?;
    Some(entries.into_iter().next()?.content)
}

/// The helper: `boomrust --keep-copy`. It answers with one entry, or with none.
pub fn keep() -> bool {
    helper::end_quietly();
    let mut input = std::io::stdin().lock();
    let mut id = [0; 8];
    let Some(key) = Key::read(&mut input) else {
        return false;
    };
    if input.read_exact(&mut id).is_err() {
        return false;
    }
    let id = u64::from_le_bytes(id);
    let content = match clipboard::copied() {
        Clip::Nothing => None,
        Clip::Text(text, look) => Some(Content::Text(text.into(), look)),
        Clip::Picture(picture) => {
            let kept = vault::keep(&key, &folder(), id, &picture);
            kept.ok().flatten().map(Content::Picture)
        }
    };
    let entry = content.map(|content| Entry {
        id,
        time: 0,
        is_pinned: false,
        content,
    });
    history::write(&mut std::io::stdout().lock(), entry.as_slice()).is_ok()
}
