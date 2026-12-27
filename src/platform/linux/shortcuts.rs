//! Keys that work in every program.

use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use x11rb::{
    connection::Connection,
    errors::ReplyError,
    protocol::{
        ErrorKind, Event,
        xproto::{ConnectionExt as _, GrabMode, Mapping, ModMask},
    },
};

use super::{
    events::on_main_thread,
    keyboard,
    x11::{KeyMap, X11, failed},
};
use crate::core::shortcut::Shortcut;

/// A shortcut as X11 knows it. Several keys can have the same letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotKey {
    codes: Vec<u8>,
    held: u16,
}

impl HotKey {
    pub fn is(&self, code: u8, held: u16) -> bool {
        self.held == held && self.codes.contains(&code)
    }
}

/// The keys that count for a shortcut.
const HELD: u16 = 0b0100_1101;

/// Listens for shortcuts on X11.
pub struct Keys {
    x11: Arc<X11>,
    map: Mutex<KeyMap>,
}

/// What happens on the main thread.
#[derive(Clone, Copy)]
pub struct Handler {
    pub pressed: fn(u8, u16),
    /// The keyboard has other letters now, so all shortcuts have to be set again.
    pub changed: fn(),
    /// The display server is gone, and with it the whole session.
    pub ended: fn(),
}

fn is_other_layout(event: &Event) -> bool {
    matches!(event, Event::MappingNotify(event) if event.request == Mapping::KEYBOARD)
}

fn is_down(connection: &impl Connection, code: u8) -> bool {
    let keys = connection.query_keymap().map(|asked| asked.reply());
    let Ok(Ok(keys)) = keys else {
        return false;
    };
    keys.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0
}

impl Keys {
    pub fn listen(handler: Handler) -> Result<Self, String> {
        let x11 = Arc::new(X11::connect()?);
        let map = Mutex::new(KeyMap::new(&x11)?);
        let listener = x11.clone();
        thread::spawn(move || {
            let connection = &listener.connection;
            while let Ok(event) = connection.wait_for_event() {
                let Event::KeyPress(event) = event else {
                    if is_other_layout(&event) {
                        on_main_thread(handler.changed);
                    }
                    continue;
                };
                // X11 gives all keys to boomrust until this one is up, but the capture screen needs
                // them now.
                let _ = connection.ungrab_keyboard(x11rb::CURRENT_TIME);
                let _ = connection.flush();
                let (code, held) = (event.detail, u16::from(event.state) & HELD);
                on_main_thread(move || (handler.pressed)(code, held));
                // While a key is held, it repeats itself.
                while is_down(connection, code) {
                    thread::sleep(Duration::from_millis(30));
                }
                while let Ok(Some(event)) = connection.poll_for_event() {
                    if is_other_layout(&event) {
                        on_main_thread(handler.changed);
                    }
                }
            }
            on_main_thread(handler.ended);
        });
        Ok(Self { x11, map })
    }

    /// Reads the letters on the keys again.
    pub fn update(&self) {
        if let Ok(map) = KeyMap::new(&self.x11) {
            *self.map.lock().unwrap_or_else(PoisonError::into_inner) = map;
        }
    }

    pub fn find(&self, shortcut: Shortcut) -> Result<HotKey, String> {
        let unknown = "This key can't be used in a shortcut.";
        let named = keyboard::named(shortcut).ok_or(unknown)?;
        let map = self.map.lock().unwrap_or_else(PoisonError::into_inner);
        let mut codes = map.codes(named.symbol);
        if codes.is_empty() {
            // A layout without this letter. X11 counts eight more than Linux.
            codes.push(named.place + 8);
        }
        let mut held = 0;
        for (is_held, mask) in [
            (shortcut.shift, ModMask::SHIFT),
            (shortcut.control, ModMask::CONTROL),
            (shortcut.option, ModMask::M1),
            (shortcut.command, ModMask::M4),
        ] {
            if is_held {
                held |= u16::from(mask);
            }
        }
        Ok(HotKey { codes, held })
    }

    /// X11 wants every key with every lock that can be on.
    fn all(key: &HotKey) -> impl Iterator<Item = (u8, ModMask)> {
        let (caps, num) = (u16::from(ModMask::LOCK), u16::from(ModMask::M2));
        let held = [0, caps, num, caps | num].map(|locks| ModMask::from(key.held | locks));
        let codes = key.codes.clone().into_iter();
        codes.flat_map(move |code| held.map(|held| (code, held)))
    }

    pub fn turn_on(&self, key: &HotKey) -> Result<(), String> {
        let (connection, root) = (&self.x11.connection, self.x11.screen.root);
        for (code, held) in Self::all(key) {
            let asked =
                connection.grab_key(false, root, held, code, GrabMode::ASYNC, GrabMode::ASYNC);
            let result = asked.map_err(failed)?.check();
            if let Err(error) = result {
                self.turn_off(key);
                return Err(match error {
                    ReplyError::X11Error(error) if error.error_kind == ErrorKind::Access => {
                        "Another app already uses it.".into()
                    }
                    error => failed(error),
                });
            }
        }
        Ok(())
    }

    pub fn turn_off(&self, key: &HotKey) {
        let (connection, root) = (&self.x11.connection, self.x11.screen.root);
        for (code, held) in Self::all(key) {
            let _ = connection.ungrab_key(code, root, held);
        }
        let _ = connection.flush();
    }
}
