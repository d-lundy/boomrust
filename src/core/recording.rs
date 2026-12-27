//! What to record of a display.

use super::{geometry::Area, selection::PixelRect};

/// The colors of the frame around the area: `accent`, and white outside it. One of them can be seen
/// on any screen.
pub const FRAME_COLOR: [u8; 3] = [0x2f, 0x6f, 0xeb];

#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// The number the system gave the display.
    pub display: u32,
    /// The area, in points from the display's top left.
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// The size of the video.
    pub pixels: (u32, u32),
    /// The computer's sound, and the microphone.
    pub sound: bool,
    pub microphone: bool,
}

impl Recording {
    /// `scale` is how many pixels make a point.
    pub fn new(display: u32, area: PixelRect, scale: f64) -> Self {
        // H.264 videos have even sides.
        let even = |side: u32| (side & !1).max(2);
        let pixels = (even(area.width), even(area.height));
        Self {
            display,
            left: f64::from(area.x) / scale,
            top: f64::from(area.y) / scale,
            width: f64::from(pixels.0) / scale,
            height: f64::from(pixels.1) / scale,
            pixels,
            sound: false,
            microphone: false,
        }
    }
}

/// One of the four thin windows that are the frame. It is white, except for `colored`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    pub area: Area,
    /// This part has the frame's color. It lies inside `area`, and both count from the same place.
    pub colored: Area,
}

/// The frame around `area` on a display. Nothing of it touches the area, so no video can show it,
/// and nothing leaves the display. A side without room is missing, so an area that is the whole
/// display has none.
pub fn frame(area: Area, display: Area, scale: f64) -> Vec<Side> {
    let units = |count: f64| ((count * scale).round() as i32).max(1);
    let around = |area: Area, by: i32| {
        Area::new(
            area.left - by,
            area.top - by,
            area.right + by,
            area.bottom + by,
        )
    };
    // Systems that scale pictures mix neighbors. The gap keeps the frame out of that.
    let hole = around(area, units(1.0));
    let color = around(hole, units(2.0));
    let all = around(color, units(1.0));
    let sides = [
        Area::new(all.left, all.top, all.right, hole.top),
        Area::new(all.left, hole.bottom, all.right, all.bottom),
        Area::new(all.left, hole.top, hole.left, hole.bottom),
        Area::new(hole.right, hole.top, all.right, hole.bottom),
    ];
    let sides = sides.map(|side| {
        let area = side.intersect(display);
        Side {
            area,
            colored: area.intersect(color),
        }
    });
    let seen = sides.into_iter().filter(|side| !side.colored.is_empty());
    seen.collect()
}

/// How long a recording has been running, for the menu bar.
pub fn time_text(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_have_even_sides_and_stay_inside_the_selection() {
        let area = |width, height| PixelRect {
            x: 100,
            y: 50,
            width,
            height,
        };
        let odd = Recording::new(1, area(801, 601), 2.0);
        assert_eq!(odd.pixels, (800, 600));
        assert_eq!((odd.left, odd.top), (50.0, 25.0));
        assert_eq!((odd.width, odd.height), (400.0, 300.0));
        assert_eq!(Recording::new(1, area(1, 1), 1.0).pixels, (2, 2));
    }

    /// What lies in both.
    fn both(a: Area, b: Area) -> u32 {
        let both = a.intersect(b);
        both.width() * both.height()
    }

    #[test]
    fn the_frame_never_touches_the_area() {
        let display = Area::new(-60, 40, 0, 90);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            for left in -60..-1 {
                for top in 40..89 {
                    for (width, height) in [(2, 2), (24, 10), (60, 50), (59, 49)] {
                        let area = Area::new(left, top, left + width, top + height);
                        if area.intersect(display) != area {
                            continue;
                        }
                        let sides = frame(area, display, scale);
                        for (n, side) in sides.iter().enumerate() {
                            assert_eq!(both(side.area, area), 0);
                            assert_eq!(side.area.intersect(display), side.area);
                            assert_eq!(side.colored.intersect(side.area), side.colored);
                            for other in &sides[n + 1..] {
                                assert_eq!(both(side.area, other.area), 0);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_frame_has_the_sides_that_have_room() {
        let display = Area::of_size(1920, 1080);
        assert!(frame(display, display, 1.0).is_empty());
        let left_half = Area::of_size(960, 1080);
        assert_eq!(
            frame(left_half, display, 2.0),
            [Side {
                area: Area::new(962, 0, 968, 1080),
                colored: Area::new(962, 0, 966, 1080),
            }]
        );
        let sides = frame(Area::new(100, 200, 300, 400), display, 1.0);
        assert_eq!(sides.len(), 4);
        assert_eq!(sides[0].area, Area::new(96, 196, 304, 199));
        assert_eq!(sides[0].colored, Area::new(97, 197, 303, 199));
        assert_eq!(sides[2].area, Area::new(96, 199, 99, 401));
        assert_eq!(sides[2].colored, Area::new(97, 199, 99, 401));
    }

    #[test]
    fn times_are_short() {
        assert_eq!(time_text(0), "0:00");
        assert_eq!(time_text(75), "1:15");
        assert_eq!(time_text(3725), "1:02:05");
    }
}
