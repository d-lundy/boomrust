//! What GPUI can't say about the windows that cover the screen for drawing.

use super::{MainThread, dialog};
use crate::core::card::Card;

/// Why this can't work here.
pub fn problem_now() -> Option<&'static str> {
    problem()
}

pub fn problem() -> Option<&'static str> {
    None
}

/// Whether GPUI takes all displays for one.
pub fn is_one_display() -> bool {
    false
}

/// The card is already where it should be. Screen readers read aloud what it is about.
pub fn settle_card(_: MainThread, card: &Card) {
    match card.has_keyboard() {
        true => dialog::bring_window_forward(),
        false => dialog::say(&card.what.says()),
    }
}

/// Finishes the window that was opened last.
pub fn settle(_: MainThread, number: usize) {
    // Without the keyboard, Esc would not work until the first click.
    if number == 0 {
        dialog::bring_window_forward();
    }
}
