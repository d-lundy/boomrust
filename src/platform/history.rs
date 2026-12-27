//! The clipboard history, in the tray process. The same on every system, apart from `clipboard_watch`
//! and `clipboard`.
//!
//! This process never looks at what was copied. A short helper reads it, and answers with an entry for
//! the list, so that a huge picture or a program that hangs can't get in the way here.
//!
//! If the user wants to keep the history, every change also goes to an encrypted file, and its key to the
//! system's store for secrets. That store can ask the user something, so it is only used on threads.

use std::{
    cell::RefCell,
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::{
    clipboard,
    clipboard_watch::{self, Watch},
    helper, key_store, recent,
    stay_awake::call_at,
    system, timing,
};
use crate::core::{
    clip::Clip,
    files,
    history::{self, Content, Entry, Gone, History, Limits, Source},
    message::{self, Act},
    picture::Picture,
    settings::Settings,
    vault::{self, Key},
};

/// What this needs from the app. Everything runs on the main thread.
#[derive(Clone, Copy)]
pub struct Host {
    /// Can be called from any thread.
    pub run_soon: fn(Box<dyn FnOnce() + Send>),
    /// An open window needs the new list.
    pub changed: fn(Source),
    pub failed: fn(Source, String),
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
    is_saved: bool,
    /// The user knows that saving fails.
    told: bool,
    /// Tells it apart from earlier ones, whose helpers and timers may still come.
    number: u32,
}

struct State {
    host: Host,
    running: Option<Running>,
    /// Why it does not run, although the user wants it.
    problem: Option<String>,
    /// The saved history with this number is being opened, and then has these limits.
    opening: Option<(u32, Limits)>,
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

/// Where the pictures of this list are.
pub fn folder_of(source: Source) -> PathBuf {
    match source {
        Source::Copied => folder(),
        Source::Recent => recent::folder(),
    }
}

pub(super) fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.unwrap_or_default().as_secs()
}

/// Call this only in the one process with the icon.
pub fn start(host: Host) {
    recent::start(host);
    STATE.set(Some(State {
        host,
        running: None,
        problem: None,
        opening: None,
        count: 0,
        last_id: 0,
    }));
}

/// Does what the settings say. While the tool is off, nothing looks and nothing is kept.
pub fn follow(settings: &Settings) {
    // Then what is there stays as it is, because deleting can't be undone.
    if system::settings_file().load().history_is_unclear {
        return;
    }
    recent::follow(settings.tools().recent_captures);
    if !settings.clipboard_history {
        with(|state| state.problem = None);
        return end();
    }
    let limits = settings.history_limits();
    let is_saved = settings.save_history;
    if let Some(gone) = with_running(|running| running.history.set_limits(limits, now())) {
        if with_running(|running| running.is_saved) != Some(is_saved) {
            keep_after_quitting(is_saved);
        }
        return after_change(gone);
    }
    // The user may have turned it on in another desktop. Then a message at each start would only be in
    // the way, and Settings and the tool itself say why.
    if let Some(problem) = clipboard_watch::problem() {
        if !is_saved {
            forget_saved(false);
        }
        with(|state| state.problem = Some(problem.into()));
        return tell();
    }
    let was_opening = with(|state| state.opening.take()).flatten();
    if !is_saved {
        forget_saved(was_opening.is_some());
        begin(limits, None);
    } else if let Some((number, _)) = was_opening {
        with(|state| state.opening = Some((number, limits)));
    } else {
        open_saved(limits);
    }
}

/// `saved` is what there was before, and its key.
fn begin(limits: Limits, saved: Option<(Key, Vec<Entry>)>) {
    let begun = with(|state| {
        let is_saved = saved.is_some();
        let begin = || {
            fs::create_dir_all(folder()).map_err(|error| files::reason(&error))?;
            let (key, entries) = match saved {
                Some(saved) => saved,
                None => (Key::new()?, Vec::new()),
            };
            Ok((key, entries, Watch::new(copied)?))
        };
        let (key, entries, watch) = begin().map_err(|reason: String| (state.host, reason))?;
        state.count += 1;
        state.problem = None;
        state.running = Some(Running {
            history: History::restore(limits, state.last_id, entries),
            key,
            _watch: watch,
            is_reading: false,
            again: false,
            timer: None,
            is_saved,
            told: false,
            number: state.count,
        });
        Ok(())
    });
    if let Some(Err((host, reason))) = begun {
        with(|state| state.problem = Some(reason.clone()));
        return (host.failed)(Source::Copied, reason);
    }
    // Some of it may be too old by now.
    if let Some(gone) = with_running(|running| running.history.tidy(now())) {
        after_change(gone);
    }
}

/// What came of looking for a saved history.
enum Opened {
    /// The key, and what there was.
    Ready(Key, Vec<Entry>),
    /// A new one. There may have been one whose file was damaged.
    New { key: Key, was_damaged: bool },
    /// Nothing can be saved.
    NoStore(String),
    /// There is one, but its key can't be read now.
    Closed(String),
}

fn open_saved(limits: Limits) {
    let job = with(|state| {
        state.count += 1;
        state.opening = Some((state.count, limits));
        (state.host, state.count)
    });
    let Some((host, number)) = job else {
        return;
    };
    let done = move |opened| (host.run_soon)(Box::new(move || was_opened(number, opened)));
    use_store(move |is_newest| {
        let has_list = vault::list_path(&folder()).exists();
        let key = key_store::load();
        // The store may have waited for the user, who changed the settings meanwhile.
        if !is_newest() {
            return;
        }
        let key = match key {
            Ok(key) => key,
            Err(reason) if has_list => return done(Opened::Closed(reason)),
            Err(reason) => return done(Opened::NoStore(reason)),
        };
        let was_damaged = has_list && key.is_some();
        if let Some(key) = key.filter(|_| has_list)
            && let Some(entries) = vault::load_list(&key, &folder())
        {
            return done(Opened::Ready(key, entries));
        }
        // Without its key or its list, nobody can use what else is there.
        forget_files();
        let make = || {
            fs::create_dir_all(folder()).map_err(|error| files::reason(&error))?;
            let key = Key::new()?;
            key_store::save(&key)?;
            Ok(Opened::New { key, was_damaged })
        };
        done(make().unwrap_or_else(Opened::NoStore));
    });
}

fn was_opened(number: u32, opened: Opened) {
    let wanted = with(|state| {
        let (_, limits) = state.opening.take_if(|(opening, _)| *opening == number)?;
        Some((state.host, limits))
    });
    // The user may have turned it off meanwhile.
    let Some(Some((host, limits))) = wanted else {
        return;
    };
    match opened {
        Opened::Ready(key, entries) => begin(limits, Some((key, entries))),
        Opened::New { key, was_damaged } => {
            begin(limits, Some((key, Vec::new())));
            if was_damaged {
                (host.failed)(
                    Source::Copied,
                    "The saved clipboard history was damaged, so it starts empty.".into(),
                );
            }
        }
        Opened::NoStore(reason) => {
            forget_files();
            begin(limits, None);
            (host.failed)(Source::Copied, not_kept(&reason));
        }
        Opened::Closed(reason) => {
            let reason = format!(
                "The saved clipboard history can't be opened. {reason} Restart boomrust to try again, or \
                 turn off Keep after quitting in Settings to begin a new one."
            );
            with(|state| state.problem = Some(reason.clone()));
            (host.failed)(Source::Copied, reason);
        }
    }
}

fn not_kept(reason: &str) -> String {
    format!("The clipboard history can't be kept after boomrust quits. {reason}")
}

/// The user changed this while the history was in use.
fn keep_after_quitting(on: bool) {
    if !on {
        with_running(|running| running.is_saved = false);
        forget_list();
        return use_store(|_| key_store::forget());
    }
    let job = with(|state| {
        let running = state.running.as_mut()?;
        running.is_saved = true;
        running.told = false;
        Some((state.host, running.key.clone(), running.number))
    });
    if let Some(Some((host, key, number))) = job {
        use_store(move |_| {
            let Err(reason) = key_store::save(&key) else {
                return;
            };
            (host.run_soon)(Box::new(move || {
                let was_saved = with_running(|running| {
                    running.number == number && std::mem::take(&mut running.is_saved)
                });
                if was_saved == Some(true) {
                    forget_list();
                    (host.failed)(Source::Copied, not_kept(&reason));
                }
            }));
        });
    }
}

/// Runs work with the store for secrets, one after the other. Work that is not the newest any more when
/// its turn comes is left out, because the user has decided something else.
fn use_store(work: impl FnOnce(&dyn Fn() -> bool) + Send + 'static) {
    static NEWEST: AtomicU64 = AtomicU64::new(0);
    static TURN: Mutex<()> = Mutex::new(());
    let number = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let is_newest = || NEWEST.load(Ordering::SeqCst) == number;
        if is_newest() {
            work(&is_newest);
        }
    });
}

/// The tool was turned off, so everything is forgotten.
fn end() {
    let ended = with(|state| {
        let was_opening = state.opening.take().is_some();
        let running = state.running.take().ok_or(was_opening)?;
        state.last_id = running.history.last_id();
        Ok((state.host, running.is_saved))
    });
    let (host, is_saved) = match ended {
        Some(Ok(ended)) => ended,
        Some(Err(was_opening)) => return forget_saved(was_opening),
        None => return,
    };
    forget_files();
    if is_saved {
        use_store(|_| key_store::forget());
    }
    tell();
    (host.changed)(Source::Copied);
}

/// boomrust quits. Only a history that the user wants to keep stays, as an encrypted file.
pub fn quit() {
    recent::quit();
    let running = with(|state| {
        state.opening = None;
        state.running.take()
    });
    match running.flatten() {
        Some(running) if running.is_saved => {
            // The last change may still be on its way.
            let sealed = vault::seal_list(&running.key, running.history.entries());
            if let Ok(bytes) = sealed {
                let _ = write_list(&bytes, FILES.fetch_add(1, Ordering::SeqCst) + 1);
            }
        }
        Some(_) => forget_files(),
        None => {}
    }
}

/// Deletes what an earlier start left behind: a crash, or a history that nobody wants to keep any more.
/// If one was just being opened, a new key may be on its way to the store.
fn forget_saved(was_opening: bool) {
    if was_opening || vault::list_path(&folder()).exists() {
        use_store(|_| key_store::forget());
    }
    forget_files();
}

/// Counts what is done with the files, so that a slow thread can't bring back what was deleted.
static FILES: AtomicU64 = AtomicU64::new(0);
static FILES_IN_USE: Mutex<()> = Mutex::new(());

fn forget_files() {
    change_files(|| fs::remove_dir_all(folder()));
}

fn forget_list() {
    change_files(|| fs::remove_file(vault::list_path(&folder())));
}

fn change_files(work: impl FnOnce() -> std::io::Result<()>) {
    FILES.fetch_add(1, Ordering::SeqCst);
    let _turn = FILES_IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = work();
}

fn write_list(bytes: &[u8], number: u64) -> Result<(), String> {
    let _turn = FILES_IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    if FILES.load(Ordering::SeqCst) != number {
        return Ok(());
    }
    files::replace(&vault::list_path(&folder()), bytes)
}

/// Encrypts the list and writes it on a thread. Both can take longer than a shortcut may wait.
fn save_list() {
    let job = with(|state| {
        let running = state.running.as_ref().filter(|running| running.is_saved)?;
        // The texts are shared, not copied.
        let entries = running.history.entries().to_vec();
        Some((state.host, running.key.clone(), entries, running.number))
    });
    let Some(Some((host, key, entries, number))) = job else {
        return;
    };
    let turn = FILES.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        let sealed = vault::seal_list(&key, &entries);
        if let Err(reason) = sealed.and_then(|bytes| write_list(&bytes, turn)) {
            (host.run_soon)(Box::new(move || could_not_save(host, number, &reason)));
        }
    });
}

/// Says it once, not after each copy.
fn could_not_save(host: Host, number: u32, reason: &str) {
    let is_news = with_running(|running| {
        running.number == number && !std::mem::replace(&mut running.told, true)
    });
    if is_news == Some(true) {
        (host.failed)(
            Source::Copied,
            format!("The clipboard history could not be saved. {reason}"),
        );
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

/// Whether a restart would lose something.
pub fn has_unsaved() -> bool {
    let has_copies = with_running(|running| {
        (!running.is_saved || running.told) && !running.history.entries().is_empty()
    });
    has_copies == Some(true) || recent::has_any()
}

/// Why there is no list to show.
pub fn problem(source: Source) -> Option<String> {
    if source == Source::Recent {
        let off = "Turn on Keep recent captures in Settings, under Screenshots.";
        return recent::list().is_none().then(|| off.into());
    }
    with(|state| state.problem.clone()).flatten()
}

/// For a window: the key for the pictures, and the list.
pub fn list(source: Source) -> Option<(Key, Vec<Entry>)> {
    if source == Source::Recent {
        return recent::list();
    }
    with_running(|running| (running.key.clone(), running.history.entries().to_vec()))
}

/// The key and a single entry, for an editor.
pub fn only(source: Source, id: u64) -> Option<(Key, Vec<Entry>)> {
    let (key, mut entries) = list(source)?;
    entries.retain(|entry| entry.id == id);
    (!entries.is_empty()).then_some((key, entries))
}

/// Returns why something could not be done.
pub fn act(source: Source, act: Act) -> Option<String> {
    if source == Source::Recent {
        recent::act(act);
        return None;
    }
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
            // That is for the app.
            Act::Edit(_) => Gone::new(),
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
    save_list();
    wait_for_end();
    tell();
    if let Some(host) = with(|state| state.host) {
        (host.changed)(Source::Copied);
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
            let content = ask(&key, id, None);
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

/// Has a helper keep what was copied, or this picture.
pub(super) fn ask(key: &Key, id: u64, picture: Option<&Picture>) -> Option<Content> {
    /// The largest pictures need some seconds.
    const LONGEST: Duration = Duration::from_secs(30);
    let order = match picture {
        Some(_) => "--keep-capture",
        None => "--keep-copy",
    };
    let answer = helper::ask(order, LONGEST, |input| {
        input.write_all(key.bytes())?;
        input.write_all(&id.to_le_bytes())?;
        picture.map_or(Ok(()), |picture| message::write_picture(input, picture))
    });
    let entries = history::read(&mut answer.ok()??.as_slice())?;
    Some(entries.into_iter().next()?.content)
}

/// The helper: `boomrust --keep-copy`, or `--keep-capture` with a picture. It answers with one entry, or
/// with none.
pub fn keep(source: Source) -> bool {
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
    let clip = match source {
        Source::Copied => clipboard::copied(),
        Source::Recent => match message::read_picture(&mut input) {
            Ok(Some(picture)) => Clip::Picture(picture),
            _ => Clip::Nothing,
        },
    };
    let content = match clip {
        Clip::Nothing => None,
        Clip::Text(text, look) => Some(Content::Text(text.into(), look)),
        Clip::Picture(picture) => {
            let kept = vault::keep(&key, &folder_of(source), id, &picture);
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
