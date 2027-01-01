//! A short text that floats over everything: the countdown, and "Copied".

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification,
    NSAccessibilityPostNotificationWithUserInfo, NSApplication, NSBackingStoreType, NSColor,
    NSFont, NSPanel, NSPopUpMenuWindowLevel, NSTextField, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::CATransaction;

use super::capture;
use crate::core::{
    geometry::Area,
    recording::{self, Recording},
};

/// For sentences.
const SMALL: f64 = 15.0;

/// Disappears when dropped.
pub struct Notice {
    panel: Retained<NSPanel>,
}

impl Notice {
    /// Shows `text` near the bottom of the display that has `screen` as its frame.
    pub fn show(mtm: MainThreadMarker, screen: NSRect, text: &str, letters: f64) -> Self {
        Self::new(mtm, text, letters, |size| {
            NSPoint::new(
                (screen.origin.x + (screen.size.width - size.width) / 2.0).round(),
                (screen.origin.y + screen.size.height * 0.15).round(),
            )
        })
    }

    /// Shows `text` next to an area, where no picture of it has it. `None` if there is no room.
    pub fn beside(mtm: MainThreadMarker, what: &Recording, text: &str) -> Option<Self> {
        const GAP: i32 = 12;
        let screen = capture::frame_of(mtm, what.display)?;
        let display = Area::of_size(screen.size.width as u32, screen.size.height as u32);
        let mut has_room = true;
        let notice = Self::new(mtm, text, SMALL, |size| {
            let size = (size.width.ceil() as i32, size.height.ceil() as i32);
            let place = recording::beside(what.points(), display, size, GAP);
            has_room = place.is_some();
            let place = place.unwrap_or(display);
            // AppKit counts from the bottom.
            NSPoint::new(
                screen.origin.x + f64::from(place.left),
                screen.origin.y + screen.size.height - f64::from(place.bottom),
            )
        });
        // It has not been drawn yet.
        has_room.then_some(notice)
    }

    /// Shows `text` near the bottom of the display that has the area.
    pub fn on_display(mtm: MainThreadMarker, what: &Recording, text: &str) -> Option<Self> {
        let screen = capture::frame_of(mtm, what.display)?;
        Some(Self::show(mtm, screen, text, SMALL))
    }

    fn new(
        mtm: MainThreadMarker,
        text: &str,
        letters: f64,
        place: impl FnOnce(NSSize) -> NSPoint,
    ) -> Self {
        const SIDE: f64 = 24.0;
        const TOP: f64 = 14.0;
        let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            letters, 0.3,
        )));
        label.setTextColor(Some(&NSColor::whiteColor()));
        label.sizeToFit();
        let words = label.frame().size;
        let size = NSSize::new(words.width + SIDE * 2.0, words.height + TOP * 2.0);
        let origin = place(size);
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(origin, size),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: Rust owns the panel, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(NSPopUpMenuWindowLevel);
        panel.setHidesOnDeactivate(false);
        panel.setIgnoresMouseEvents(true);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        if let Some(view) = panel.contentView() {
            view.setWantsLayer(true);
            if let Some(layer) = view.layer() {
                let black = NSColor::blackColor().colorWithAlphaComponent(0.8);
                layer.setBackgroundColor(Some(&black.CGColor()));
                layer.setCornerRadius(12.0);
            }
            label.setFrameOrigin(NSPoint::new(SIDE, TOP));
            view.addSubview(&label);
        }
        panel.orderFrontRegardless();
        announce(mtm, text);
        Self { panel }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.close();
        // Off the screen now, so that it does not end up in a picture.
        CATransaction::flush();
    }
}

/// Reads the text aloud for people who use VoiceOver.
pub fn announce(mtm: MainThreadMarker, text: &str) {
    let app = NSApplication::sharedApplication(mtm);
    let text = NSString::from_str(text);
    let text: &AnyObject = &text;
    // SAFETY: the notification takes this key with a string.
    unsafe {
        let info = NSDictionary::from_slices(&[NSAccessibilityAnnouncementKey], &[text]);
        NSAccessibilityPostNotificationWithUserInfo(
            &app,
            NSAccessibilityAnnouncementRequestedNotification,
            Some(&info),
        );
    }
}
