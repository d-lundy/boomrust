//! Hands for the tests: each kind of desktop has its own way to pretend that someone uses the mouse
//! and the keyboard. Keys are named by their place on the keyboard, as Linux counts them.

use std::{fs::File, io::Write, os::fd::AsFd};

use boomrust::platform::x11::X11;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_pointer::ButtonState,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use xkbcommon::xkb;
use zbus::OwnedObjectPath;

pub const CONTROL: u32 = 29;
pub const SHIFT: u32 = 42;
pub const ENTER: u32 = 28;
pub const TAB: u32 = 15;
pub const ESCAPE: u32 = 1;
pub const C: u32 = 46;
pub const E: u32 = 18;
pub const L: u32 = 38;
pub const N: u32 = 49;
pub const P: u32 = 25;
pub const R: u32 = 19;
pub const LEFT: u32 = 105;
pub const RIGHT: u32 = 106;
pub const DOWN: u32 = 108;
pub const S: u32 = 31;
pub const W: u32 = 17;
pub const X: u32 = 45;

const LEFT_BUTTON: u32 = 0x110;

pub enum Hands {
    X11(Box<X11>),
    /// Sway and others with its protocols.
    Wlroots {
        queue: EventQueue<State>,
        pointer: ZwlrVirtualPointerV1,
        keyboard: ZwpVirtualKeyboardV1,
        size: (u32, u32),
        held: u32,
    },
    Kde(EventQueue<State>, OrgKdeKwinFakeInput),
    /// The last is where the pointer is. Only steps are possible.
    Gnome(zbus::Connection, OwnedObjectPath, (i16, i16)),
}

pub struct State;

impl Hands {
    pub fn new(size: (u32, u32)) -> Self {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return Self::X11(Box::new(X11::connect().unwrap()));
        }
        let connection = Connection::connect_to_env().unwrap();
        let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
        let handle = queue.handle();
        if let Ok(input) = globals.bind::<OrgKdeKwinFakeInput, _, _>(&handle, 4..=4, ()) {
            input.authenticate("boomrust".into(), "a test".into());
            queue.roundtrip(&mut State).unwrap();
            return Self::Kde(queue, input);
        }
        let pointers = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&handle, 1..=1, ());
        let Ok(pointers) = pointers else {
            return Self::gnome(size);
        };
        let keyboards: ZwpVirtualKeyboardManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
        let seat: WlSeat = globals.bind(&handle, 1..=1, ()).unwrap();
        let pointer = pointers.create_virtual_pointer(Some(&seat), &handle, ());
        let keyboard = keyboards.create_virtual_keyboard(&seat, &handle, ());
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let map = xkb::Keymap::new_from_names(
            &context,
            "",
            "",
            "us",
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        let map = map.unwrap().get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1) + "\0";
        let mut file: File = tempfile::tempfile().unwrap();
        file.write_all(map.as_bytes()).unwrap();
        keyboard.keymap(1, file.as_fd(), map.len() as u32);
        queue.roundtrip(&mut State).unwrap();
        Self::Wlroots {
            queue,
            pointer,
            keyboard,
            size,
            held: 0,
        }
    }

    fn gnome(size: (u32, u32)) -> Self {
        let hands = zbus::block_on(async {
            let connection = zbus::Connection::session().await.unwrap();
            let answer = connection
                .call_method(
                    Some("org.gnome.Mutter.RemoteDesktop"),
                    "/org/gnome/Mutter/RemoteDesktop",
                    Some("org.gnome.Mutter.RemoteDesktop"),
                    "CreateSession",
                    &(),
                )
                .await
                .unwrap();
            let session: OwnedObjectPath = answer.body().deserialize().unwrap();
            let corner = (size.0 as i16 - 1, size.1 as i16 - 1);
            Self::Gnome(connection, session, corner)
        });
        hands.tell_gnome("Start", &());
        // Into that corner, because the one at the top left opens the overview.
        hands.tell_gnome("NotifyPointerMotionRelative", &(20_000.0, 20_000.0));
        // The keyboard exists only from its first key on.
        for is_down in [true, false] {
            hands.tell_gnome("NotifyKeyboardKeycode", &(SHIFT, is_down));
        }
        hands
    }

    fn tell_gnome(&self, method: &str, body: &(impl serde::Serialize + zbus::DynamicType)) {
        let Self::Gnome(connection, session, _) = self else {
            return;
        };
        let call = connection.call_method(
            Some("org.gnome.Mutter.RemoteDesktop"),
            session,
            Some("org.gnome.Mutter.RemoteDesktop.Session"),
            method,
            body,
        );
        zbus::block_on(call).unwrap();
    }

    fn fake(x11: &X11, kind: u8, detail: u32, (x, y): (i16, i16)) {
        let root = x11.screen.root;
        x11.connection
            .xtest_fake_input(kind, detail as u8, 0, root, x, y, 0)
            .unwrap();
        x11.finish().unwrap();
    }

    pub fn move_to(&mut self, (x, y): (i16, i16)) {
        match self {
            Self::X11(x11) => Self::fake(x11, 6, 0, (x, y)),
            Self::Wlroots {
                queue,
                pointer,
                size,
                ..
            } => {
                // Two steps, as a real mouse never makes only one. Xwayland has the pointer in a
                // wrong place until the second one over a window.
                for x in [x ^ 1, x] {
                    pointer.motion_absolute(0, x as u32, y as u32, size.0, size.1);
                    pointer.frame();
                    queue.roundtrip(&mut State).unwrap();
                }
            }
            Self::Kde(queue, input) => {
                input.pointer_motion_absolute(x.into(), y.into());
                queue.roundtrip(&mut State).unwrap();
            }
            Self::Gnome(.., at) => {
                let step = (f64::from(x - at.0), f64::from(y - at.1));
                *at = (x, y);
                self.tell_gnome("NotifyPointerMotionRelative", &step);
            }
        }
    }

    pub fn button(&mut self, is_down: bool) {
        match self {
            Self::X11(x11) => Self::fake(x11, if is_down { 4 } else { 5 }, 1, (0, 0)),
            Self::Wlroots { queue, pointer, .. } => {
                let state = match is_down {
                    true => ButtonState::Pressed,
                    false => ButtonState::Released,
                };
                pointer.button(0, LEFT_BUTTON, state);
                pointer.frame();
                queue.roundtrip(&mut State).unwrap();
            }
            Self::Kde(queue, input) => {
                input.button(LEFT_BUTTON, is_down.into());
                queue.roundtrip(&mut State).unwrap();
            }
            Self::Gnome(..) => {
                self.tell_gnome("NotifyPointerButton", &(LEFT_BUTTON as i32, is_down));
            }
        }
    }

    pub fn key(&mut self, key: u32, is_down: bool) {
        match self {
            // X11 counts eight more.
            Self::X11(x11) => Self::fake(x11, if is_down { 2 } else { 3 }, key + 8, (0, 0)),
            Self::Wlroots {
                queue,
                keyboard,
                held,
                ..
            } => {
                keyboard.key(0, key, is_down.into());
                let bit = match key {
                    SHIFT => 1,
                    CONTROL => 4,
                    _ => 0,
                };
                *held = if is_down { *held | bit } else { *held & !bit };
                keyboard.modifiers(*held, 0, 0, 0);
                queue.roundtrip(&mut State).unwrap();
            }
            Self::Kde(queue, input) => {
                input.keyboard_key(key, is_down.into());
                queue.roundtrip(&mut State).unwrap();
            }
            Self::Gnome(..) => self.tell_gnome("NotifyKeyboardKeycode", &(key, is_down)),
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Nothing that these say matters here.
macro_rules! silent {
    ($($object:ty),*) => {
        $(impl Dispatch<$object, ()> for State {
            fn event(
                _: &mut Self,
                _: &$object,
                _: <$object as Proxy>::Event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        })*
    };
}

silent!(
    WlSeat,
    OrgKdeKwinFakeInput,
    ZwlrVirtualPointerManagerV1,
    ZwlrVirtualPointerV1,
    ZwpVirtualKeyboardManagerV1,
    ZwpVirtualKeyboardV1
);
