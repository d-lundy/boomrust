//! What GPUI can't say about the windows that cover the screen for drawing.

use super::{MainThread, dialog};

/// Why this can't work here.
pub fn problem_now() -> Option<&'static str> {
    problem()
}

pub fn problem() -> Option<&'static str> {
    None
}

/// Finishes the window that was opened last.
pub fn settle(_: MainThread, number: usize) {
    // Without the keyboard, Esc would not work until the first click.
    if number == 0 {
        dialog::bring_window_forward();
    }
}
