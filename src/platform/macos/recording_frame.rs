//! The frame around the area while it is recorded.
//!
//! Four thin windows, one for each side, so nothing lies over the area itself. Their place alone
//! keeps them out of the video.

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSPopUpMenuWindowLevel, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction};

use super::capture;
use crate::core::{
    geometry::Area,
    recording::{self, FRAME_COLOR, Recording, Side},
};

/// Disappears when dropped.
pub struct RecordingFrame {
    panels: Vec<Retained<NSPanel>>,
}

impl RecordingFrame {
    /// Shows it on the display that is recorded, if that is still there.
    pub fn show(mtm: MainThreadMarker, what: &Recording) -> Option<Self> {
        let screen = capture::frame_of(mtm, what.display)?;
        let display = Area::of_size(screen.size.width as u32, screen.size.height as u32);
        // Windows start at whole points. An area can start between two.
        let area = Area::new(
            what.left.floor() as i32,
            what.top.floor() as i32,
            (what.left + what.width).ceil() as i32,
            (what.top + what.height).ceil() as i32,
        );
        let sides = recording::frame(area, display, 1.0);
        let panels = sides.iter().map(|side| panel(mtm, screen, side)).collect();
        Some(Self { panels })
    }

    /// For the tests.
    pub fn windows(&self) -> impl Iterator<Item = &NSPanel> {
        self.panels.iter().map(|panel| &**panel)
    }
}

fn panel(mtm: MainThreadMarker, screen: NSRect, side: &Side) -> Retained<NSPanel> {
    let size = |area: Area| NSSize::new(area.width().into(), area.height().into());
    let Side { area, colored } = *side;
    let origin = NSPoint::new(
        screen.origin.x + f64::from(area.left),
        screen.origin.y + screen.size.height - f64::from(area.bottom),
    );
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(origin, size(area)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: Rust owns the panel, so AppKit must not release it on close.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setLevel(NSPopUpMenuWindowLevel);
    panel.setHidesOnDeactivate(false);
    panel.setIgnoresMouseEvents(true);
    panel.setHasShadow(false);
    panel.setBackgroundColor(Some(&NSColor::whiteColor()));
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    // On every Space, because the recording shows the display and not one Space.
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    if let Some(view) = panel.contentView() {
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            let [red, green, blue] = FRAME_COLOR.map(|part| f64::from(part) / 255.0);
            let color = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0);
            let line = CALayer::new();
            let left = colored.left - area.left;
            let up = area.bottom - colored.bottom;
            let start = NSPoint::new(left.into(), up.into());
            line.setFrame(NSRect::new(start, size(colored)));
            line.setBackgroundColor(Some(&color.CGColor()));
            layer.addSublayer(&line);
        }
    }
    panel.orderFrontRegardless();
    panel
}

impl Drop for RecordingFrame {
    fn drop(&mut self) {
        for panel in &self.panels {
            panel.orderOut(None);
            panel.close();
        }
        CATransaction::flush();
    }
}
