//! How the desktop is asked to stay awake. Each has its own way, and all of them end it when boomrust
//! leaves the bus.
//!
//! - GNOME, Cinnamon and MATE: the session manager.
//! - KDE, Xfce and others: two interfaces of freedesktop.org, one for the computer, one for the display.
//! - Without either, for example in Sway: logind, which swayidle also asks. It knows only one kind of
//!   rest, so the display stays on as well. `systemd-inhibit --list` lists who asked.

use std::time::{SystemTime, UNIX_EPOCH};

use zbus::Connection;

use super::{
    bus::{self, APP_ID},
    events::on_main_thread,
};
use crate::platform::awake::REASON;

const SESSION: &str = "org.gnome.SessionManager";
const SESSION_PATH: &str = "/org/gnome/SessionManager";
const POWER: &str = "org.freedesktop.PowerManagement";
const POWER_INTERFACE: &str = "org.freedesktop.PowerManagement.Inhibit";
const POWER_PATH: &str = "/org/freedesktop/PowerManagement/Inhibit";
const DISPLAY: &str = "org.freedesktop.ScreenSaver";
const DISPLAY_PATH: &str = "/org/freedesktop/ScreenSaver";

/// Something that was asked for, and how to take it back.
struct Asked {
    service: &'static str,
    path: &'static str,
    interface: &'static str,
    method: &'static str,
    /// What the service calls it.
    number: u32,
}

impl Drop for Asked {
    fn drop(&mut self) {
        // Without an answer, the service is gone, and with it what was asked.
        let _ = bus::call(
            self.service,
            self.path,
            self.interface,
            self.method,
            &self.number,
        );
    }
}

/// As long as this exists, the computer stays awake.
pub struct Hold {
    _asked: Vec<Asked>,
    /// logind ends it when this is closed.
    _file: Option<zbus::OwnedFd>,
}

fn ask_session(with_display: bool) -> zbus::Result<Asked> {
    // From the documentation of the interface: 4 is sleep, 8 is the idle session.
    let kinds: u32 = if with_display { 4 | 8 } else { 4 };
    let body = (APP_ID, 0u32, REASON, kinds);
    let answer = bus::call(SESSION, SESSION_PATH, SESSION, "Inhibit", &body)?;
    Ok(Asked {
        service: SESSION,
        path: SESSION_PATH,
        interface: SESSION,
        method: "Uninhibit",
        number: answer.body().deserialize()?,
    })
}

fn ask_freedesktop(
    service: &'static str,
    path: &'static str,
    interface: &'static str,
) -> zbus::Result<Asked> {
    let answer = bus::call(service, path, interface, "Inhibit", &(APP_ID, REASON))?;
    Ok(Asked {
        service,
        path,
        interface,
        method: "UnInhibit",
        number: answer.body().deserialize()?,
    })
}

fn ask_logind() -> zbus::Result<zbus::OwnedFd> {
    const LOGIND: &str = "org.freedesktop.login1";
    zbus::block_on(async {
        // The file is all that is needed, so this connection ends here.
        let connection = Connection::system().await?;
        let answer = connection
            .call_method(
                Some(LOGIND),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &("idle", "boomrust", REASON, "block"),
            )
            .await?;
        answer.body().deserialize()
    })
}

impl Hold {
    /// `with_display` also keeps the display on.
    pub fn new(with_display: bool) -> Result<Self, String> {
        let hold = |asked| {
            Ok(Self {
                _asked: asked,
                _file: None,
            })
        };
        if let Ok(session) = ask_session(with_display) {
            return hold(vec![session]);
        }
        if let Ok(power) = ask_freedesktop(POWER, POWER_PATH, POWER_INTERFACE) {
            let mut asked = vec![power];
            if with_display {
                let display = ask_freedesktop(DISPLAY, DISPLAY_PATH, DISPLAY);
                asked.push(display.map_err(|error| {
                    format!("This desktop did not agree to keep the display on: {error}")
                })?);
            }
            return hold(asked);
        }
        match ask_logind() {
            Ok(file) => Ok(Self {
                _asked: Vec::new(),
                _file: Some(file),
            }),
            Err(error) => Err(format!("This desktop did not agree to stay awake: {error}")),
        }
    }
}

/// Runs `work` on the main thread at this time of day, or as soon as the computer wakes up after it.
pub fn call_at(time: SystemTime, work: impl FnOnce() + Send + 'static) {
    let time = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    // The other timers stand still while the computer sleeps. One that is not needed any more ends
    // with its time, and `work` finds out that nothing is left to do.
    std::thread::spawn(move || {
        let until = libc::timespec {
            tv_sec: time.as_secs() as _,
            // A moment later, so that it is never too early.
            tv_nsec: 999_999_999,
        };
        // SAFETY: the time is valid, and nobody wants to know what is left.
        while unsafe {
            libc::clock_nanosleep(
                libc::CLOCK_REALTIME,
                libc::TIMER_ABSTIME,
                &until,
                std::ptr::null_mut(),
            )
        } == libc::EINTR
        {}
        on_main_thread(work);
    });
}
