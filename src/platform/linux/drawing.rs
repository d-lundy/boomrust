//! What GPUI can't say about the windows that cover the screen for drawing.

use std::{sync::OnceLock, thread::sleep, time::Duration};

use super::{MainThread, system, wayland, x11};
use crate::core::{card::Near, selection::PointRect};

/// Why this can't work here. GNOME on Wayland has no way to put a window above the others, and without
/// a compositor X11 shows black where a window should be clear.
pub fn problem_now() -> Option<&'static str> {
    if system::has_wayland() {
        return (!wayland::has_layers())
            .then_some("Not possible here: this desktop lets no program draw over the others");
    }
    (!x11::can_be_clear()).then_some(
        "Not possible here: this desktop has no see-through windows. It needs a compositor",
    )
}

/// The same for a window, which asks each time it is drawn.
pub fn problem() -> Option<&'static str> {
    static PROBLEM: OnceLock<Option<&str>> = OnceLock::new();
    *PROBLEM.get_or_init(problem_now)
}

/// The displays of X11, without the panels, in its pixels.
pub fn areas() -> Vec<PointRect> {
    x11::X11::connect().map_or_else(|_| Vec::new(), |x11| x11.free_areas())
}

/// Puts the card next to what was copied. For X11, GPUI knows only one large display.
pub fn settle_card(_: MainThread, near: Near, _: &str) {
    if system::has_wayland() {
        return;
    }
    let Ok(x11) = x11::X11::connect() else {
        return;
    };
    let free = (near.screen.width, near.screen.height);
    for _ in 0..50 {
        let is_done = x11.move_newest(|size| {
            let (left, top) = near.place(free, size);
            (near.screen.x as i32 + left, near.screen.y as i32 + top)
        });
        if is_done {
            return;
        }
        sleep(Duration::from_millis(10));
    }
}

/// Finishes the window that was opened last, which is for the display with this number.
pub fn settle(_: MainThread, number: usize) {
    if system::has_wayland() {
        return;
    }
    let Ok(x11) = x11::X11::connect() else {
        return;
    };
    let areas = x11.free_areas();
    let Some(area) = areas.get(number) else {
        return;
    };
    // The window may need a moment to appear.
    for _ in 0..50 {
        if x11.cover_with_newest(*area, number == 0) {
            return;
        }
        sleep(Duration::from_millis(10));
    }
}
