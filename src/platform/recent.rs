//! The last captures, in the tray process, for somebody who wants one back. They are encrypted files, and
//! the key is only in memory: when boomrust quits, both are gone.
//!
//! This process never encodes a picture. A short helper does it, so that its memory is gone afterwards.

use std::{cell::RefCell, fs, path::PathBuf, thread};

use super::{
    history::{self, Host},
    system,
};
use crate::core::{
    files,
    history::{Content, Entry, Gone, History, Limits, Source},
    message::Act,
    picture::Picture,
    vault::{self, Key},
};

/// The oldest go when new ones need their place, or at the end, so there is no timer.
const LIMITS: Limits = Limits {
    entries: 20,
    days: u32::MAX,
    disk: 200 * 1024 * 1024,
};

struct Running {
    history: History,
    key: Key,
    /// The user knows that keeping them fails.
    told: bool,
    /// Tells it apart from earlier ones, whose helpers may still come.
    number: u32,
}

struct State {
    host: Host,
    running: Option<Running>,
    /// How many there were.
    count: u32,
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

pub(super) fn folder() -> PathBuf {
    system::data_folder().join("recent")
}

pub(super) fn start(host: Host) {
    STATE.set(Some(State {
        host,
        running: None,
        count: 0,
    }));
}

/// Turned off, everything is forgotten at once.
pub(super) fn follow(on: bool) {
    let is_running = with_running(|_| ()).is_some();
    if on == is_running {
        if !on {
            // A crash can leave files behind. Nobody can read them any more.
            forget_files();
        }
        return;
    }
    if !on {
        quit();
        if let Some(host) = with(|state| state.host) {
            (host.changed)(Source::Recent);
        }
        return;
    }
    forget_files();
    let key = fs::create_dir_all(folder())
        .map_err(|error| files::reason(&error))
        .and_then(|()| Key::new());
    let host = with(|state| {
        state.count += 1;
        let key = match key {
            Ok(key) => key,
            Err(reason) => return Some((state.host, reason)),
        };
        state.running = Some(Running {
            history: History::new(LIMITS, 0),
            key,
            told: false,
            number: state.count,
        });
        None
    });
    if let Some(Some((host, reason))) = host {
        (host.failed)(Source::Recent, reason);
    }
}

pub(super) fn quit() {
    if with(|state| state.running.take()).flatten().is_some() {
        forget_files();
    }
}

fn forget_files() {
    let _ = fs::remove_dir_all(folder());
}

/// Keeps a capture that was used, if the user wants that.
pub fn keep(picture: &Picture) {
    let job = with(|state| {
        let running = state.running.as_mut()?;
        let id = running.history.next_id();
        Some((state.host, running.key.clone(), id, running.number))
    });
    let Some(Some((host, key, id, number))) = job else {
        return;
    };
    let picture = picture.clone();
    thread::spawn(move || {
        let content = history::ask(&key, id, Some(&picture));
        drop(picture);
        (host.run_soon)(Box::new(move || arrived(number, id, content)));
    });
}

fn arrived(number: u32, id: u64, content: Option<Content>) {
    let mut is_news = false;
    let gone = with_running(|running| {
        if running.number != number {
            return None;
        }
        let Some(Content::Picture(kept)) = content else {
            is_news = !std::mem::replace(&mut running.told, true);
            return None;
        };
        running.told = false;
        Some(running.history.add_picture(id, kept, history::now()))
    });
    match gone.flatten() {
        Some(gone) => after_change(gone),
        None => vault::remove(&folder(), id),
    }
    if is_news && let Some(host) = with(|state| state.host) {
        let reason =
            "A capture could not be kept. The disk may be full, or the picture is too large.";
        (host.failed)(Source::Recent, reason.into());
    }
}

fn after_change(gone: Gone) {
    let folder = folder();
    for id in gone {
        vault::remove(&folder, id);
    }
    if let Some(host) = with(|state| state.host) {
        (host.changed)(Source::Recent);
    }
}

pub(super) fn list() -> Option<(Key, Vec<Entry>)> {
    with_running(|running| (running.key.clone(), running.history.entries().to_vec()))
}

pub(super) fn has_any() -> bool {
    with_running(|running| !running.history.entries().is_empty()) == Some(true)
}

pub(super) fn act(act: Act) {
    let gone = with_running(|running| match act {
        Act::Remove(id) => running.history.remove(id),
        Act::Clear => running.history.clear(),
        // Its window does not offer these.
        Act::Pin(_) | Act::Unpin(_) | Act::Edit(_) => Gone::new(),
    });
    if let Some(gone) = gone {
        after_change(gone);
    }
}
