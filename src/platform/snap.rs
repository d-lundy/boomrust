//! Moves the window in front. How that is done differs, and is in `front_window` of each system.

use std::cell::RefCell;

use super::front_window::{self, Id};
use crate::core::snap::{Moves, Place, inside, is_near};

thread_local! {
    static MOVES: RefCell<Moves<Id>> = RefCell::default();
}

/// Says why not, in words for the user.
pub fn snap(place: Place) -> Result<(), String> {
    let front = front_window::find()?;
    let target = MOVES.with_borrow(|moves| moves.target(&front.window, place, &front.areas));
    let target = target.ok_or("boomrust has not moved this window")?;
    let mut now = front.put(target.frame)?;
    if target.is_maximized {
        front.maximize();
    }
    if let Some(area) = target.area {
        // It may not get as small as it should.
        let better = inside(now, area);
        if !is_near(now, better) {
            now = front.put(better)?;
        }
    }
    MOVES.with_borrow_mut(|moves| moves.remember(&front.window, place, now));
    Ok(())
}

/// Forgets where the windows were.
pub fn forget() {
    MOVES.take();
}
