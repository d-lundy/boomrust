//! Keeps the computer awake, in the tray process. The same on every system, apart from `stay_awake`.
//!
//! Each system ends it by itself when boomrust is gone, also after a crash.

use std::{cell::RefCell, time::SystemTime};

use super::{
    stay_awake::{Hold, call_at},
    system::local_time,
};
use crate::core::{
    awake::{Awake, Clock, Length, Wish},
    settings::Settings,
};

/// Other programs and tools of the system show this as the reason.
pub const REASON: &str = "Keep Awake is on in boomrust";

/// What this needs from the app. Everything runs on the main thread.
#[derive(Clone, Copy)]
pub struct Host {
    /// In the menu and as the icon.
    pub show: fn(Option<Awake>),
    pub tell: fn(&str),
    pub failed: fn(String),
}

struct Running {
    awake: Awake,
    hold: Hold,
    /// Tells it apart from earlier ones, whose timers may still come.
    number: u32,
}

struct State {
    host: Host,
    running: Option<Running>,
    /// How many there were.
    count: u32,
    display_sleeps: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

pub fn start(host: Host, settings: &Settings) {
    STATE.set(Some(State {
        host,
        running: None,
        count: 0,
        display_sleeps: settings.display_sleeps,
    }));
}

pub fn now() -> Option<Awake> {
    with(|state| state.running.as_ref().map(|running| running.awake)).flatten()
}

pub fn is_running() -> bool {
    now().is_some()
}

/// Does what the settings say. While the tool is off, nothing is kept awake.
pub fn follow(settings: &Settings) {
    if !settings.keep_awake {
        end();
    }
    let failed = with(|state| {
        if state.display_sleeps == settings.display_sleeps {
            return None;
        }
        state.display_sleeps = settings.display_sleeps;
        let running = state.running.as_mut()?;
        // The old one ends after the new one has begun.
        match Hold::new(!settings.display_sleeps) {
            Ok(hold) => running.hold = hold,
            Err(reason) => return Some((state.host, reason)),
        }
        None
    });
    if let Some((host, reason)) = failed.flatten() {
        (host.failed)(reason);
    }
}

pub fn answer(wish: Wish) {
    match wish {
        Wish::Start(length) => begin(length),
        Wish::Toggle if !is_running() => begin(Length::UntilStopped),
        Wish::Stop | Wish::Toggle => {
            if let Some(host) = end() {
                (host.tell)("No longer kept awake");
            }
        }
    }
}

/// Until this time of day.
pub fn until(clock: Clock) {
    begin(Length::Until(clock));
}

fn begin(length: Length) {
    let begun = with(|state| {
        let hold = Hold::new(!state.display_sleeps).map_err(|reason| (state.host, reason))?;
        state.count += 1;
        let now = local_time();
        let awake = Awake::new(length, SystemTime::now(), now);
        state.running = Some(Running {
            awake,
            hold,
            number: state.count,
        });
        Ok((state.host, awake, state.count, length.says(now)))
    });
    match begun {
        Some(Ok((host, awake, number, says))) => {
            wait_for_end(awake, number);
            (host.show)(Some(awake));
            (host.tell)(&says);
        }
        Some(Err((host, reason))) => (host.failed)(reason),
        None => {}
    }
}

fn wait_for_end(awake: Awake, number: u32) {
    if let Some(until) = awake.until() {
        call_at(until, move || time_came(number));
    }
}

fn time_came(number: u32) {
    let running = with(|state| {
        let running = state.running.as_ref()?;
        (running.number == number).then_some(running.awake)
    });
    match running.flatten() {
        Some(awake) if awake.is_over(SystemTime::now()) => {
            if let Some(host) = end() {
                (host.tell)("The time is over, no longer kept awake");
            }
        }
        // Too early, for example because somebody set the clock back.
        Some(awake) => wait_for_end(awake, number),
        None => {}
    }
}

/// `None` if nothing was running.
fn end() -> Option<Host> {
    let host = with(|state| state.running.take().map(|_| state.host)).flatten()?;
    (host.show)(None);
    Some(host)
}
