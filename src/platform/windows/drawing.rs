//! What GPUI can't say about the windows that cover the screen for drawing.

use super::{MainThread, dialog};
use crate::core::card::Near;

/// Why this can't work here.
pub fn problem_now() -> Option<&'static str> {
    problem()
}

pub fn problem() -> Option<&'static str> {
    None
}

/// The card is already where it should be. Screen readers read aloud what it is about.
pub fn settle_card(_: MainThread, _: Near, says: &str) {
    dialog::say(says);
}

/// Finishes the window that was opened last.
pub fn settle(_: MainThread, number: usize) {
    // Without the keyboard, Esc would not work until the first click.
    if number == 0 {
        dialog::bring_window_forward();
    }
}
