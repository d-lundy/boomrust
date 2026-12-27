//! Notices that something was copied. macOS tells nobody, so this looks twice a second at a number that
//! macOS counts up. It is the only thing in boomrust that looks again and again, and only while the
//! clipboard history is on.

use std::cell::Cell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSPasteboardAccessBehavior;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

const EVERY: f64 = 0.5;

pub struct Watch {
    timer: Retained<NSTimer>,
}

impl Watch {
    pub fn new(work: fn()) -> Result<Self, String> {
        let board = super::clipboard::board();
        let last = Cell::new(board.changeCount());
        let look = RcBlock::new(move |_| {
            let now = board.changeCount();
            if last.replace(now) != now {
                work();
            }
        });
        // SAFETY: the block stays on this thread, which is the main one.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(EVERY, true, &look) };
        // macOS can then do it together with other work, instead of waking up the processor for it.
        timer.setTolerance(EVERY / 2.0);
        // SAFETY: the mode is a constant of the system.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        Ok(Self { timer })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

/// Why this can't work here at all.
pub fn problem() -> Option<&'static str> {
    None
}

/// What the user has to allow first.
pub fn advice() -> Option<&'static str> {
    let access = super::clipboard::board().accessBehavior();
    match access {
        NSPasteboardAccessBehavior::AlwaysDeny => Some(
            "macOS does not let boomrust see what other apps copy. Allow it in System Settings, under \
             Privacy & Security, Paste from Other Apps.",
        ),
        NSPasteboardAccessBehavior::Ask => Some(
            "macOS asks each time boomrust looks at what another app copied. To stop that, choose Allow for \
             boomrust in System Settings, under Privacy & Security, Paste from Other Apps.",
        ),
        _ => None,
    }
}
