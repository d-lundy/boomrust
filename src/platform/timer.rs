//! The timer, in the tray process. The same on every system, apart from `call_at`.
//!
//! The system wakes boomrust at the end, so nothing runs in between.

use std::{cell::RefCell, time::SystemTime};

use super::{stay_awake::call_at, timing};
use crate::core::{
    settings::Settings,
    timer::{Span, Timer, Wish},
};

/// What this needs from the app. Everything runs on the main thread.
#[derive(Clone, Copy)]
pub struct Host {
    /// In the menu.
    pub show: fn(Option<Timer>),
    pub tell: fn(&str),
    /// The time is up. This has to be noticed, so it has a sound, and stays until the user closes it.
    pub ring: fn(String),
}

struct State {
    host: Host,
    running: Option<Timer>,
    /// How many there were. It tells them apart, because the end of an earlier one still comes.
    count: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

pub fn start(host: Host) {
    STATE.set(Some(State {
        host,
        running: None,
        count: 0,
    }));
}

pub fn now() -> Option<Timer> {
    with(|state| state.running).flatten()
}

pub fn is_running() -> bool {
    now().is_some()
}

/// While the tool is off, no timer runs.
pub fn follow(settings: &Settings) {
    if !settings.timer {
        end();
    }
}

pub fn answer(wish: Wish) {
    match wish {
        Wish::Start(span) => begin(span),
        Wish::Stop => {
            if let Some((host, _)) = end() {
                (host.tell)("Timer stopped");
            }
        }
    }
}

fn begin(span: Span) {
    let begun = with(|state| {
        let timer = Timer::new(span, SystemTime::now())?;
        state.count += 1;
        state.running = Some(timer);
        Some((state.host, timer, state.count))
    });
    if let Some((host, timer, number)) = begun.flatten() {
        wait_for_end(timer, number);
        (host.show)(Some(timer));
        (host.tell)(&timer.says());
    }
}

fn wait_for_end(timer: Timer, number: u32) {
    call_at(timer.until(), move || time_came(number));
}

fn time_came(number: u32) {
    let running = with(|state| state.running.filter(|_| state.count == number));
    let now = SystemTime::now();
    match running.flatten() {
        Some(timer) if timer.is_over(now) => {
            if let Some((host, timer)) = end() {
                let message = timer.message(now);
                timing::tell_timer(&message);
                (host.ring)(message);
            }
        }
        // Too early, for example because somebody set the clock back.
        Some(timer) => wait_for_end(timer, number),
        None => {}
    }
}

/// `None` if nothing was running.
fn end() -> Option<(Host, Timer)> {
    let ended = with(|state| Some((state.host, state.running.take()?))).flatten()?;
    (ended.0.show)(None);
    Some(ended)
}
