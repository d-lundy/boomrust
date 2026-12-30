//! What GPUI can't say about the windows that cover the screen for drawing.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

/// Why this can't work here.
pub fn problem_now() -> Option<&'static str> {
    problem()
}

pub fn problem() -> Option<&'static str> {
    None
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
