//! What GPUI can't say about the windows that cover the screen for drawing.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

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

/// The card has a shadow of its own. macOS would draw another one around it.
pub fn settle_card(mtm: MainThreadMarker, _: &Card) {
    for window in NSApplication::sharedApplication(mtm).windows() {
        window.setHasShadow(false);
    }
}

/// Finishes the window that was opened last. This process has no others.
pub fn settle(mtm: MainThreadMarker, _: usize) {
    for window in NSApplication::sharedApplication(mtm).windows() {
        // Where nothing is drawn, clicks would go through to what is below. Only when this was said once,
        // macOS stops looking at the pixels.
        window.setIgnoresMouseEvents(false);
        // It would go around everything that is drawn.
        window.setHasShadow(false);
    }
}
