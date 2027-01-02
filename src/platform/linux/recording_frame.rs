//! The frame around the area while it is recorded.
//!
//! The recorder's process owns it, so it can never stay behind. It is four thin windows, one for each
//! side, and nothing lies over the area itself: desktops have no other way to keep a window out of
//! a recording. On Wayland it needs a desktop that lets a program say where a window goes. GNOME
//! does not, so there is none. X11 windows get a
//! shadow there, which reaches into the area.

use std::time::Duration;

use super::{recorder::Order, system, wayland, x11};
use crate::core::{
    geometry::Area,
    recording::{Side, frame},
    selection::PointRect,
};

/// Disappears when dropped.
pub enum RecordingFrame {
    X11(x11::frame::Frame),
    Wayland(wayland::Frame),
}

impl RecordingFrame {
    /// `None` if it can't be shown, which is no reason to stop.
    pub fn show(order: &Order) -> Option<Self> {
        if system::has_wayland() {
            return wayland::Frame::show(order).ok().map(Self::Wayland);
        }
        x11::frame::Frame::show(order).ok().map(Self::X11)
    }

    /// Shows it until this process ends, for the time before the recorder has its own.
    pub fn stay(order: Order) {
        std::thread::spawn(move || {
            let mut frame = Self::show(&order);
            while frame.as_mut().is_some_and(Self::is_right) {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }

    /// Does what the desktop asks for. Returns false when the display has changed or is gone, so that
    /// the frame would be in the wrong place.
    pub fn is_right(&mut self) -> bool {
        match self {
            Self::X11(frame) => frame.is_right(),
            Self::Wayland(frame) => frame.is_right(),
        }
    }
}

/// The sides, from the display's top left. `display` has the units in which the desktop places
/// windows, and `scale` is how many of them one unit of the design has.
pub fn sides(order: &Order, display: PointRect, scale: f64) -> Vec<Side> {
    let (across, down) = order.shown;
    let (width, height) = order.size();
    let place =
        |pixels: u32, all: u32, units: f64| f64::from(pixels) * units / f64::from(all.max(1));
    // Outwards to whole units. A bit of patience with numbers that are hardly more than whole.
    const HARDLY: f64 = 1e-6;
    let start = |place: f64| (place + HARDLY).floor() as i32;
    let end = |place: f64| (place - HARDLY).ceil() as i32;
    let area = Area::new(
        start(place(order.area.x, across, display.width)),
        start(place(order.area.y, down, display.height)),
        end(place(order.area.x + width, across, display.width)),
        end(place(order.area.y + height, down, display.height)),
    );
    let all = Area::of_size(display.width as u32, display.height as u32);
    frame(area, all, scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::selection::PixelRect;

    #[test]
    fn it_stays_outside_at_every_scale() {
        for (scale, units) in [
            (1.0, 1920.0),
            (1.25, 1536.0),
            (1.5, 1280.0),
            (1.75, 1097.0),
            (2.0, 960.0),
        ] {
            for start in 10..80 {
                for length in [2, 33, 64, 101] {
                    let order = Order {
                        display: "DP-1".into(),
                        place: (0.0, 0.0),
                        is_only: true,
                        shown: (1920, 1920),
                        area: PixelRect {
                            x: start,
                            y: start,
                            width: length,
                            height: length,
                        },
                    };
                    let display = PointRect {
                        x: 0.0,
                        y: 0.0,
                        width: units,
                        height: units,
                    };
                    let sides = sides(&order, display, 1.0);
                    assert_eq!(sides.len(), 4);
                    let recorded = f64::from(start)..f64::from(start + (length & !1).max(2));
                    // Desktops can be off by nearly one pixel when they round.
                    let pixel = |unit: i32| f64::from(unit) * 1920.0 / units;
                    assert!(
                        pixel(sides[0].area.bottom) <= recorded.start - 0.99,
                        "{scale}"
                    );
                    assert!(pixel(sides[1].area.top) >= recorded.end + 0.99, "{scale}");
                    assert!(
                        pixel(sides[2].area.right) <= recorded.start - 0.99,
                        "{scale}"
                    );
                    assert!(pixel(sides[3].area.left) >= recorded.end + 0.99, "{scale}");
                }
            }
        }
    }
}
