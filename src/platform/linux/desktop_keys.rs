//! Shortcuts that the desktop keeps for boomrust. On Wayland a program cannot see keys that are pressed
//! in other programs, so it asks the desktop. The user has the last word on the keys, there.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use zbus::{MatchRule, Message, ObjectPath, Variant, message::Type};

use super::{
    bus::{self, Answer, Listening, Results},
    events::on_main_thread,
    keyboard, system,
};
use crate::core::{
    settings::Settings,
    shortcut::{Keeper, Purpose, readable},
};

const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";

pub fn keeper() -> Keeper {
    // The portal of KDE 5 says that it keeps shortcuts, but forgets every one.
    let is_kde_5 = || std::env::var("KDE_SESSION_VERSION").is_ok_and(|version| version == "5");
    if !system::has_wayland() {
        Keeper::Boomrust
    } else if is_kde_5() {
        Keeper::User
    } else if bus::portal_version("GlobalShortcuts").is_some() {
        Keeper::Desktop
    } else {
        Keeper::User
    }
}

/// What the desktop calls the keys for each `Purpose`. `None` means that there are none.
pub type Bound = [Option<String>; Purpose::COUNT];

/// What happens on the main thread.
#[derive(Clone, Copy)]
pub struct Handler {
    /// With a token that lets the capture screen have the keyboard.
    pub pressed: fn(Purpose, Option<String>),
    pub bound: fn(Bound),
}

/// The shortcuts that boomrust asked for. The desktop keeps them until `close`.
pub struct Binding(Arc<Held>);

#[derive(Default)]
struct Held {
    is_over: AtomicBool,
    parts: Mutex<Option<(String, [Listening; 2])>>,
}

/// A session of the desktop has a fixed name, so there can only be one at a time.
static TURN: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Binding {
    /// Waits for the desktop.
    fn close(self) {
        self.0.is_over.store(true, Ordering::Relaxed);
        let _turn = lock(&TURN);
        if let Some((session, listening)) = lock(&self.0.parts).take() {
            drop(listening);
            let _ = bus::close_session(&session);
        }
    }
}

/// Asks the desktop for the shortcuts of the tools that are on, which can take as long as the user
/// needs. The ones from before end first. With no tool on, nothing is left.
pub fn bind(settings: &Settings, before: Option<Binding>, handler: Handler) -> Option<Binding> {
    let wanted = Purpose::ALL
        .into_iter()
        .filter(|purpose| settings.is_on(purpose.tool()));
    let wishes: Wishes = wanted
        .map(|purpose| {
            let keys = settings.shortcut_for(purpose);
            (purpose, keys.and_then(keyboard::trigger))
        })
        .collect();
    let held = (!wishes.is_empty()).then(|| Arc::new(Held::default()));
    let new = held.clone().map(Binding);
    if before.is_some() || held.is_some() {
        std::thread::spawn(move || {
            if let Some(before) = before {
                before.close();
            }
            let Some(held) = held else { return };
            let bound = ask(wishes, &held, handler).unwrap_or_default();
            on_main_thread(move || {
                if !held.is_over.load(Ordering::Relaxed) {
                    (handler.bound)(bound);
                }
            });
        });
    }
    new
}

type Wishes = Vec<(Purpose, Option<String>)>;

fn ask(wishes: Wishes, held: &Held, handler: Handler) -> zbus::Result<Bound> {
    let turn = lock(&TURN);
    if held.is_over.load(Ordering::Relaxed) {
        return Ok(Bound::default());
    }
    // Always the same name: KDE can keep the keys under it.
    let options = HashMap::from([("session_handle_token", "boomrust".into())]);
    let answer = bus::ask_portal("GlobalShortcuts", "CreateSession", options, |o| (o,))?;
    let session = match answer {
        Answer::Yes(mut results) => results.remove("session_handle"),
        _ => None,
    };
    let session = session.and_then(|session| String::try_from(session).ok());
    let session = session.ok_or(zbus::Error::InvalidReply)?;
    // Listen first, so that no key is lost.
    let signal = |name: &'static str| {
        let rule = MatchRule::builder().msg_type(Type::Signal);
        rule.interface(INTERFACE).member(name).build()
    };
    let mine = session.clone();
    let pressed = bus::listen(signal("Activated")?, move |message| {
        if let Some((purpose, token)) = pressed(&message, &mine) {
            on_main_thread(move || (handler.pressed)(purpose, token));
        }
    })?;
    let mine = session.clone();
    let changed = bus::listen(signal("ShortcutsChanged")?, move |message| {
        let body = message.body();
        let changed = body.deserialize::<(ObjectPath, Vec<(String, Results)>)>();
        if let Ok((session, list)) = changed
            && session.as_str() == mine
        {
            let bound = bound(list);
            on_main_thread(move || (handler.bound)(bound));
        }
    })?;
    *lock(&held.parts) = Some((session.clone(), [pressed, changed]));
    drop(turn);
    // KDE opens its settings whenever it is asked for shortcuts, so ask only for new ones.
    let path = ObjectPath::try_from(session)?;
    let known = bus::ask_portal("GlobalShortcuts", "ListShortcuts", HashMap::new(), |o| {
        (path.clone(), o)
    });
    if let Ok(Answer::Yes(results)) = known {
        let list = shortcuts(results);
        let has = |(purpose, _): &(Purpose, _)| list.iter().any(|(key, _)| key == purpose.key());
        if wishes.iter().all(has) {
            return Ok(bound(list));
        }
    }
    let list = wishes.into_iter().map(|(purpose, trigger)| {
        let mut look: HashMap<&str, Variant> = HashMap::new();
        look.insert("description", purpose.name().into());
        if let Some(trigger) = trigger {
            look.insert("preferred_trigger", trigger.into());
        }
        (purpose.key(), look)
    });
    let list: Vec<_> = list.collect();
    let answer = bus::ask_portal("GlobalShortcuts", "BindShortcuts", HashMap::new(), |o| {
        (path, list.clone(), "", o)
    })?;
    let Answer::Yes(results) = answer else {
        return Ok(Bound::default());
    };
    Ok(bound(shortcuts(results)))
}

fn shortcuts(mut results: Results) -> Vec<(String, Results)> {
    let list = results.remove("shortcuts").map(Variant::from);
    let list = list.and_then(|list| Vec::<(String, Results)>::try_from(list).ok());
    list.unwrap_or_default()
}

fn bound(list: Vec<(String, Results)>) -> Bound {
    let mut bound = Bound::default();
    for (key, mut look) in list {
        let words = look.remove("trigger_description");
        let words = words.and_then(|words| String::try_from(words).ok());
        if let Some(purpose) = Purpose::from_key(&key) {
            bound[purpose as usize] = words
                .filter(|words| !words.trim().is_empty())
                .map(|words| readable(&words));
        }
    }
    bound
}

fn pressed(message: &Message, mine: &str) -> Option<(Purpose, Option<String>)> {
    let body = message.body();
    let (session, key, _, mut more): (ObjectPath, String, u64, Results) =
        body.deserialize().ok()?;
    let token = more.remove("activation_token");
    let token = token.and_then(|token| String::try_from(token).ok());
    let purpose = Purpose::from_key(&key)?;
    (session.as_str() == mine).then_some((purpose, token))
}
