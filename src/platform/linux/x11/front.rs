//! The window in front, through what window managers have agreed on (Extended Window Manager Hints).

use std::time::{Duration, Instant};

use x11rb::{
    properties::WmSizeHints,
    protocol::xproto::{
        Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _,
        EventMask, Window as Number,
    },
};

use super::{Edges, X11, failed};
use crate::core::{
    selection::PointRect,
    snap::{Window, is_near},
};

/// The number of the window.
pub type Id = Number;

/// How long the window manager has to do it. Usually it needs a few milliseconds.
const PATIENCE: Duration = Duration::from_millis(300);

/// The request comes from the user, not from the window itself.
const FROM_USER: u32 = 2;

pub struct Front {
    pub window: Window<Id>,
    /// The free part of each display.
    pub areas: Vec<PointRect>,
    x11: X11,
}

pub fn find(x11: X11) -> Result<Front, String> {
    const NONE: &str = "There is no window in front";
    let atoms = &x11.atoms;
    let active = x11.numbers(x11.screen.root, atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW);
    let window = active.first().copied().filter(|window| *window != 0);
    let window = window.ok_or(NONE)?;
    let kinds = x11.numbers(window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
    let is_desktop = |kind: &Atom| {
        [
            atoms._NET_WM_WINDOW_TYPE_DESKTOP,
            atoms._NET_WM_WINDOW_TYPE_DOCK,
        ]
        .contains(kind)
    };
    if kinds.iter().any(is_desktop) {
        return Err(NONE.into());
    }
    let state = x11.numbers(window, atoms._NET_WM_STATE, AtomEnum::ATOM);
    if state.contains(&atoms._NET_WM_STATE_FULLSCREEN) {
        return Err("A full-screen window stays where it is".into());
    }
    let limits = WmSizeHints::get_normal_hints(&x11.connection, window).ok();
    let limits = limits.and_then(|cookie| cookie.reply().ok().flatten());
    let is_fixed = limits
        .is_some_and(|limits| limits.min_size.is_some() && limits.min_size == limits.max_size);
    let frame = x11.frame(window).ok_or(NONE)?;
    // To hear when the window has moved, or is no longer maximized.
    let news = EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE;
    let news = ChangeWindowAttributesAux::new().event_mask(news);
    x11.connection
        .change_window_attributes(window, &news)
        .map_err(failed)?;
    Ok(Front {
        window: Window {
            id: window,
            frame,
            is_sizable: !is_fixed,
            is_maximized: is_maximized(&x11, window),
        },
        areas: x11.free_areas(),
        x11,
    })
}

fn is_maximized(x11: &X11, window: Id) -> bool {
    let state = x11.numbers(window, x11.atoms._NET_WM_STATE, AtomEnum::ATOM);
    [
        x11.atoms._NET_WM_STATE_MAXIMIZED_HORZ,
        x11.atoms._NET_WM_STATE_MAXIMIZED_VERT,
    ]
    .iter()
    .any(|part| state.contains(part))
}

impl Front {
    fn is_maximized(&self) -> bool {
        is_maximized(&self.x11, self.window.id)
    }

    /// Asks the window manager for something.
    fn request(&self, what: Atom, words: [u32; 5]) -> Result<(), String> {
        let event = ClientMessageEvent::new(32, self.window.id, what, words);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let connection = &self.x11.connection;
        connection
            .send_event(false, self.x11.screen.root, to, event)
            .map_err(failed)?;
        // Not only on its way: this connection may end right after that.
        connection
            .get_input_focus()
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok(())
    }

    fn set_maximized(&self, on: bool) -> Result<(), String> {
        let atoms = &self.x11.atoms;
        let both = [
            atoms._NET_WM_STATE_MAXIMIZED_HORZ,
            atoms._NET_WM_STATE_MAXIMIZED_VERT,
        ];
        self.request(
            atoms._NET_WM_STATE,
            [on.into(), both[0], both[1], FROM_USER, 0],
        )
    }

    /// Returns where the window really is after that.
    pub fn put(&self, target: PointRect) -> Result<PointRect, String> {
        let until = Instant::now() + PATIENCE;
        if self.is_maximized() {
            self.set_maximized(false)?;
            // Many windows have no shadow while they are maximized.
            while self.is_maximized() && self.x11.next_event(until)?.is_some() {}
        }
        let mut edges = self.x11.edges(self.window.id);
        let mut now = self.put_with(target, edges)?;
        // The window manager may give the window its edges back only after a moment.
        for _ in 0..2 {
            let new = self.x11.edges(self.window.id);
            if is_near(now, target) || new == edges {
                break;
            }
            edges = new;
            now = self.put_with(target, edges)?;
        }
        Ok(now)
    }

    fn put_with(
        &self,
        target: PointRect,
        ([left, right, top, bottom], shadow): Edges,
    ) -> Result<PointRect, String> {
        const GONE: &str = "This window can't be moved";
        /// The place counts for the top left of the frame.
        const NORTH_WEST: u32 = 1;
        const PLACE: u32 = 0b0011 << 8;
        const SIZE: u32 = 0b1100 << 8;
        let mut what = NORTH_WEST | PLACE | FROM_USER << 12;
        if self.window.is_sizable {
            what |= SIZE;
        }
        let size = |outside: f64, edges: f64| (outside - edges).max(1.0) as u32;
        self.request(
            self.x11.atoms._NET_MOVERESIZE_WINDOW,
            [
                what,
                (target.x - shadow[0]) as i32 as u32,
                (target.y - shadow[2]) as i32 as u32,
                size(target.width, left + right - shadow[0] - shadow[1]),
                size(target.height, top + bottom - shadow[2] - shadow[3]),
            ],
        )?;
        let until = Instant::now() + PATIENCE;
        loop {
            let now = self.x11.frame(self.window.id).ok_or(GONE)?;
            if is_near(now, target) || self.x11.next_event(until)?.is_none() {
                return Ok(now);
            }
        }
    }

    pub fn maximize(&self) {
        // Whatever goes wrong, the window is already where it was.
        let _ = self.set_maximized(true);
    }
}
