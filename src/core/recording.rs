//! What to record of a display.

use super::{design, geometry::Area, selection::PixelRect};

/// The colors of the frame around the area: `accent`, and white outside it. One of them can be seen
/// on any screen.
pub const FRAME_COLOR: [u8; 3] = design::ACCENT;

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
    /// Whether the video shows the mouse pointer.
    pub pointer: bool,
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
            pointer: true,
        }
    }

    /// The area in whole points. It can start between two, so this may be a little larger.
    pub fn points(&self) -> Area {
        Area::new(
            self.left.floor() as i32,
            self.top.floor() as i32,
            (self.left + self.width).ceil() as i32,
            (self.top + self.height).ceil() as i32,
        )
    }

    /// Only the display and the area, for another process.
    pub fn area_line(&self) -> String {
        let (width, height) = self.pixels;
        format!(
            "{} {} {} {} {} {width} {height}",
            self.display, self.left, self.top, self.width, self.height
        )
    }

    pub fn from_area_line(line: &str) -> Option<Self> {
        let parts: Vec<&str> = line.split(' ').collect();
        let &[display, left, top, width, height, across, down] = parts.as_slice() else {
            return None;
        };
        let number = |text: &str| text.parse().ok().filter(|n: &f64| n.is_finite());
        let side = |text: &str| text.parse().ok().filter(|side| *side > 0);
        Some(Self {
            display: display.parse().ok()?,
            left: number(left)?,
            top: number(top)?,
            width: number(width).filter(|width| *width > 0.0)?,
            height: number(height).filter(|height| *height > 0.0)?,
            pixels: (side(across)?, side(down)?),
            sound: false,
            microphone: false,
            pointer: true,
        })
    }
}

/// Where a hint of this height fits next to the area, so that no picture shows it: below, above, or
/// beside it. `None` if there is no room.
pub fn beside(area: Area, display: Area, (width, height): (i32, i32), gap: i32) -> Option<Area> {
    let middle = (area.left + area.right - width) / 2;
    let left = middle.min(display.right - width).max(display.left);
    let center = (area.top + area.bottom - height) / 2;
    let top = center.min(display.bottom - height).max(display.top);
    let places = [
        (left, area.bottom + gap),
        (left, area.top - gap - height),
        (area.right + gap, top),
        (area.left - gap - width, top),
    ];
    let places = places.map(|(left, top)| Area::new(left, top, left + width, top + height));
    places.into_iter().find(|place| {
        place.left >= display.left
            && place.top >= display.top
            && place.right <= display.right
            && place.bottom <= display.bottom
    })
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

    #[test]
    fn an_area_arrives_as_it_was_given() {
        let area = PixelRect {
            x: 7,
            y: 3,
            width: 801,
            height: 600,
        };
        let what = Recording::new(3, area, 1.5);
        assert_eq!(Recording::from_area_line(&what.area_line()), Some(what));
        for wrong in [
            "",
            "1 2 3 4 5 6",
            "1 0 0 NaN 5 6 7",
            "1 0 0 0 5 6 7",
            "1 0 0 5 5 0 7",
            "1 0 0 5 5 7 7 7",
        ] {
            assert_eq!(Recording::from_area_line(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn hints_stand_where_there_is_room() {
        let display = Area::new(0, 0, 1000, 800);
        let place = |area| beside(area, display, (300, 50), 10);
        // Below, above, to the right, to the left.
        assert_eq!(
            place(Area::new(100, 100, 500, 400)),
            Some(Area::new(150, 410, 450, 460))
        );
        assert_eq!(
            place(Area::new(900, 100, 1000, 790)),
            Some(Area::new(700, 40, 1000, 90))
        );
        assert_eq!(
            place(Area::new(0, 0, 500, 800)),
            Some(Area::new(510, 375, 810, 425))
        );
        assert_eq!(
            place(Area::new(400, 0, 1000, 800)),
            Some(Area::new(90, 375, 390, 425))
        );
        assert_eq!(place(display), None);
    }

    proptest::proptest! {
        #[test]
        fn hints_never_touch_the_area(
            left in 0..900i32, top in 0..700i32, width in 1..1000i32, height in 1..800i32,
            size in (1..1200, 1..900),
        ) {
            let display = Area::new(0, 0, 1000, 800);
            let area = Area::new(left, top, (left + width).min(1000), (top + height).min(800));
            if let Some(hint) = beside(area, display, size, 12) {
                let apart = hint.right + 12 <= area.left || hint.left >= area.right + 12
                    || hint.bottom + 12 <= area.top || hint.top >= area.bottom + 12;
                proptest::prop_assert!(apart, "{hint:?}");
                proptest::prop_assert!(hint.left >= 0 && hint.top >= 0);
                proptest::prop_assert!(hint.right <= 1000 && hint.bottom <= 800);
            }
        }
    }
}
