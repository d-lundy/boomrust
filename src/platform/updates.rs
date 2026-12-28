//! Looks for a newer boomrust and puts it in place, in the tray process. The same on every system,
//! apart from `install`.
//!
//! Nothing is asked of the network before the user has agreed, or asked for it.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{install, system};
use crate::core::{
    files,
    update::{Problem, Release, Source, Stage, Version, Watch, Wish},
};

const DAY: u64 = 24 * 60 * 60;
/// How long to wait after it failed, for example without a network.
const RETRY: u64 = 60 * 60;
/// boomrust itself comes first.
const FIRST: u64 = 10;

/// What this needs from the app. Everything runs on the main thread.
#[derive(Clone, Copy)]
pub struct Host {
    /// Can be called from any thread.
    pub run_soon: fn(Box<dyn FnOnce() + Send>),
    pub after: fn(u32, fn()),
    pub is_allowed: fn() -> bool,
    /// Whether something is open that a restart would close.
    pub is_busy: fn() -> bool,
    pub show: fn(&Stage),
    pub failed: fn(String),
    /// This version is new here.
    pub updated: fn(Version),
    pub restart: fn(),
}

struct State {
    host: Host,
    source: Source,
    stage: Stage,
    /// What was found.
    release: Option<Release>,
    /// Where the download is that only has to be put in place.
    ready: Option<PathBuf>,
    is_cancelled: Arc<AtomicBool>,
    looked: Option<u64>,
    /// When it last failed.
    failed: Option<u64>,
    is_looking: bool,
    /// The user chose the update while boomrust was looking.
    is_wanted: bool,
    /// Runs until it is time to look again.
    has_timer: bool,
    /// It is time, and a moment later it starts.
    is_soon: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs())
}

/// Seconds until it is time to look again.
fn wait(looked: Option<u64>, failed: Option<u64>, now: u64) -> u64 {
    let left = |since: Option<u64>, pause: u64| match since {
        // A clock that was wrong before must not stop it for years.
        Some(since) if since <= now => (since + pause).saturating_sub(now),
        _ => 0,
    };
    left(looked, DAY).max(left(failed, RETRY))
}

/// What has to be known after a restart.
#[derive(Debug, Default, PartialEq)]
struct Record {
    looked: Option<u64>,
    /// The version that was being put in place.
    updating: Option<Version>,
}

impl Record {
    fn file() -> PathBuf {
        system::data_folder().join("updates.txt")
    }

    fn parse(text: &str) -> Self {
        let mut record = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("looked", time)) => record.looked = time.parse().ok(),
                Some(("updating", version)) => record.updating = Version::parse(version),
                _ => {}
            }
        }
        record
    }

    fn text(&self) -> String {
        let looked = self.looked.map(|time| format!("looked={time}\n"));
        let updating = self.updating.map(|version| format!("updating={version}\n"));
        looked.into_iter().chain(updating).collect()
    }

    /// Without it, boomrust only looks again too early.
    fn save(&self) {
        let _ = files::replace(&Self::file(), self.text().as_bytes());
    }
}

/// Where a download is until it is in place. Only the user can write there.
fn folder() -> PathBuf {
    system::data_folder().join("update")
}

fn empty_folder() -> Result<PathBuf, Problem> {
    let folder = folder();
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir(&folder)?;
    Ok(folder)
}

/// Whether this boomrust can look for updates at all.
pub fn exist() -> bool {
    Source::standard().is_some()
}

/// Call this once, when the event loop runs.
pub fn start(host: Host) {
    let Some(source) = Source::standard() else {
        return;
    };
    let _ = fs::remove_dir_all(folder());
    let text = fs::read_to_string(Record::file()).unwrap_or_default();
    let mut record = Record::parse(&text);
    let current = source.current();
    let updating = record.updating.take();
    if updating.is_some() {
        record.save();
    }
    STATE.set(Some(State {
        host,
        source,
        stage: Stage::Quiet,
        release: None,
        ready: None,
        is_cancelled: Arc::default(),
        looked: record.looked,
        failed: None,
        is_looking: false,
        is_wanted: false,
        has_timer: false,
        is_soon: false,
    }));
    if updating == Some(current) {
        (host.updated)(current);
    }
    (host.after)(FIRST as u32 * 1000, look_if_due);
}

pub fn stage() -> Stage {
    with(|state| state.stage.clone()).unwrap_or_default()
}

fn set(stage: Stage) {
    let host = with(|state| {
        let is_new = state.stage != stage;
        state.stage = stage.clone();
        is_new.then_some(state.host)
    });
    if let Some(Some(host)) = host {
        (host.show)(&stage);
    }
}

/// Call this after a setting may have changed. It also runs when it is time to look again. Timers
/// stand still while the computer sleeps, so it is good that captures lead here too.
pub fn look_if_due() {
    let Some(host) = with(|state| state.host) else {
        return;
    };
    if !(host.is_allowed)() {
        return;
    }
    let next = with(|state| {
        let left = wait(state.looked, state.failed, now());
        let (flag, next): (_, (u32, fn())) = match left {
            // Not in the middle of a capture.
            0 => (&mut state.is_soon, (3000, soon)),
            // If it comes too early, it only starts the next one.
            _ => (&mut state.has_timer, (left.min(DAY) as u32 * 1000, timer)),
        };
        (!std::mem::replace(flag, true)).then_some(next)
    });
    if let Some(Some((milliseconds, work))) = next {
        (host.after)(milliseconds, work);
    }
}

fn soon() {
    let host = with(|state| {
        state.is_soon = false;
        state.host
    });
    if host.is_some_and(|host| (host.is_allowed)()) {
        look(false);
    }
}

fn timer() {
    with(|state| state.has_timer = false);
    look_if_due();
}

/// Asks for the newest version. What goes wrong shows only if the user asked for it.
fn look(by_user: bool) {
    let is_free = with(|state| {
        let is_free = !matches!(state.stage, Stage::Getting(..) | Stage::Ready(_));
        is_free && !std::mem::replace(&mut state.is_looking, true)
    });
    if by_user && !matches!(stage(), Stage::Getting(..) | Stage::Ready(_)) {
        // Also if boomrust is just looking by itself.
        set(Stage::Looking);
    }
    if is_free != Some(true) {
        return;
    }
    let Some((host, source)) = with(|state| (state.host, state.source.clone())) else {
        return;
    };
    thread::spawn(move || {
        let found = empty_folder().and_then(|folder| source.look(&folder));
        let _ = fs::remove_dir_all(folder());
        (host.run_soon)(Box::new(move || looked(found)));
    });
}

fn looked(found: Result<Option<Release>, Problem>) {
    let by_user = stage() == Stage::Looking;
    let is_wanted = with(|state| {
        state.is_looking = false;
        if found.is_ok() {
            state.looked = Some(now());
            state.failed = None;
            let record = Record {
                looked: state.looked,
                updating: None,
            };
            record.save();
        } else {
            state.failed = Some(now());
        }
        std::mem::take(&mut state.is_wanted)
    });
    if is_wanted == Some(true) {
        return update_after(found);
    }
    match found {
        Ok(Some(release)) => {
            let by_itself = release.has_file() && install::is_possible();
            let version = release.version;
            with(|state| state.release = Some(release));
            set(Stage::Found(version, by_itself));
        }
        Ok(None) => {
            with(|state| state.release = None);
            set(if by_user { Stage::Newest } else { Stage::Quiet });
        }
        Err(problem) if by_user => set(Stage::Failed(problem.to_string())),
        Err(_) => {}
    }
    look_if_due();
}

/// The user chose the update while boomrust was looking for one. A newer one is as good, and if the
/// look failed, the known one still is.
fn update_after(found: Result<Option<Release>, Problem>) {
    if let Ok(found) = found {
        with(|state| state.release = found);
    }
    let release = with(|state| {
        let release = state.release.as_ref()?;
        let is_cancelled = state.is_cancelled.load(Ordering::Relaxed);
        Some((release.version, release.has_file(), is_cancelled))
    });
    match release.flatten() {
        Some((version, has_file, is_cancelled)) => {
            set(Stage::Found(version, has_file && install::is_possible()));
            if !is_cancelled && has_file {
                update();
            }
        }
        None => set(Stage::Newest),
    }
    look_if_due();
}

/// Does what the user chose in a window or the menu.
pub fn answer(wish: Wish) {
    match wish {
        Wish::Look => look(true),
        Wish::Update => update(),
        Wish::Cancel => {
            with(|state| state.is_cancelled.store(true, Ordering::Relaxed));
        }
        Wish::News => open_page(),
    }
}

fn open_page() {
    let page = with(|state| Some(state.source.page(state.release.as_ref()?.version)));
    if let Some(Some(page)) = page {
        system::open_page(&page);
    }
}

fn update() {
    let Stage::Found(version, by_itself) = stage() else {
        return;
    };
    if !by_itself {
        return open_page();
    }
    // Both use the same folder. `looked` goes on with this.
    let is_looking = with(|state| {
        state.is_wanted = state.is_looking;
        state.is_cancelled = Arc::default();
        state.is_looking
    });
    if is_looking == Some(true) {
        return set(Stage::Getting(version, 0));
    }
    let work = with(|state| {
        state.is_cancelled = Arc::default();
        let release = state.release.clone()?;
        let is_cancelled = state.is_cancelled.clone();
        Some((state.host, state.source.clone(), release, is_cancelled))
    });
    let Some(Some((host, source, release, is_cancelled))) = work else {
        return;
    };
    set(Stage::Getting(version, 0));
    thread::spawn(move || {
        let progress = move |percent| {
            (host.run_soon)(Box::new(move || {
                if matches!(stage(), Stage::Getting(..)) {
                    set(Stage::Getting(version, percent));
                }
            }));
        };
        let watch = Watch {
            is_cancelled: &is_cancelled,
            progress: &progress,
        };
        let got = empty_folder().and_then(|folder| source.download(&release, &folder, &watch));
        let ready = match got {
            Ok(download) => install::prepare(&download, version).map_err(Some),
            Err(Problem::Cancelled) => Err(None),
            Err(problem) => Err(Some(problem.to_string())),
        };
        (host.run_soon)(Box::new(move || got_it(version, ready)));
    });
}

fn got_it(version: Version, ready: Result<PathBuf, Option<String>>) {
    match ready {
        Ok(ready) => {
            with(|state| state.ready = Some(ready));
            set(Stage::Ready(version));
            go_on();
        }
        Err(reason) => {
            let _ = fs::remove_dir_all(folder());
            match reason {
                Some(reason) => fail(reason),
                None => set(Stage::Found(version, true)),
            }
        }
    }
}

fn fail(reason: String) {
    set(Stage::Failed(reason.clone()));
    if let Some(host) = with(|state| state.host) {
        (host.failed)(reason);
    }
}

/// Puts the update in place as soon as nothing else is open. The app calls this after everything it
/// does, so nothing has to look again and again.
pub fn go_on() {
    let waiting = with(|state| state.ready.is_some().then_some(state.host));
    let Some(Some(host)) = waiting else {
        return;
    };
    if (host.is_busy)() {
        return;
    }
    let ready = with(|state| {
        let version = state.release.as_ref()?.version;
        let record = Record {
            looked: state.looked,
            updating: Some(version),
        };
        record.save();
        state.ready.take()
    });
    if let Some(Some(ready)) = ready
        && let Err(reason) = install::put_in_place(&ready, host.restart)
    {
        fail(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_a_day_and_later_after_a_failure() {
        let time = 1000 * DAY;
        assert_eq!(wait(None, None, time), 0);
        assert_eq!(wait(Some(time), None, time), DAY);
        assert_eq!(wait(Some(time), None, time + DAY - 1), 1);
        assert_eq!(wait(Some(time), None, time + DAY), 0);
        assert_eq!(wait(None, Some(time), time + 60), RETRY - 60);
        assert_eq!(wait(Some(time - DAY), Some(time), time + RETRY), 0);
        assert_eq!(wait(Some(time + DAY), None, time), 0, "the clock was wrong");
    }

    #[test]
    fn the_record_survives_and_nonsense_is_ignored() {
        let record = Record {
            looked: Some(12),
            updating: Version::parse("1.2.3"),
        };
        assert_eq!(Record::parse(&record.text()), record);
        assert_eq!(Record::parse("looked=-1\nupdating=1\nx"), Record::default());
    }
}
