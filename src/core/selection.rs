//! Selection math. Everything here is plain numbers with the origin at the top left,
//! so it can be tested without a screen.

/// A rectangle in whole pixels of the captured picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A rectangle in screen points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl PointRect {
    /// The same rectangle with `by` more on every side.
    pub fn grown(self, by: f64) -> Self {
        Self {
            x: self.x - by,
            y: self.y - by,
            width: self.width + by * 2.0,
            height: self.height + by * 2.0,
        }
    }
}

/// Turns a drag between two points into pixels.
///
/// Partly covered pixels count as selected, and the result never leaves the picture.
/// Returns `None` when the drag covers nothing.
pub fn from_drag(
    start: (f64, f64),
    end: (f64, f64),
    scale: f64,
    picture: (u32, u32),
) -> Option<PixelRect> {
    let (left, right) = span(start.0, end.0, scale, picture.0);
    let (top, bottom) = span(start.1, end.1, scale, picture.1);
    (right > left && bottom > top).then(|| PixelRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

fn span(a: f64, b: f64, scale: f64, limit: u32) -> (u32, u32) {
    let limit = f64::from(limit);
    let low = (a.min(b) * scale).floor().clamp(0.0, limit);
    let high = (a.max(b) * scale).ceil().clamp(0.0, limit);
    (low as u32, high as u32)
}

impl PixelRect {
    pub fn to_points(self, scale: f64) -> PointRect {
        PointRect {
            x: f64::from(self.x) / scale,
            y: f64::from(self.y) / scale,
            width: f64::from(self.width) / scale,
            height: f64::from(self.height) / scale,
        }
    }

    /// The size as shown to the user.
    pub fn label(self) -> String {
        format!("{} × {}", self.width, self.height)
    }
}

/// The four areas around `selection`: above, below, left and right. They never overlap.
pub fn surroundings(selection: PointRect, screen: (f64, f64)) -> [PointRect; 4] {
    let right = selection.x + selection.width;
    let bottom = selection.y + selection.height;
    [
        PointRect {
            x: 0.0,
            y: 0.0,
            width: screen.0,
            height: selection.y,
        },
        PointRect {
            x: 0.0,
            y: bottom,
            width: screen.0,
            height: (screen.1 - bottom).max(0.0),
        },
        PointRect {
            x: 0.0,
            y: selection.y,
            width: selection.x,
            height: selection.height,
        },
        PointRect {
            x: right,
            y: selection.y,
            width: (screen.0 - right).max(0.0),
            height: selection.height,
        },
    ]
}

/// Puts the size label above the selection, or inside its top edge when there is no room,
/// and keeps it on the screen.
pub fn label_origin(selection: PointRect, label: (f64, f64), screen: (f64, f64)) -> (f64, f64) {
    const GAP: f64 = 6.0;
    let above = selection.y - label.1 - GAP;
    let y = if above >= 0.0 {
        above
    } else {
        selection.y + GAP
    };
    (
        selection.x.min(screen.0 - label.0).max(0.0),
        y.min(screen.1 - label.1).max(0.0),
    )
}

/// Puts the buttons below the selection, above it when there is no room, or else inside
/// its bottom edge. `above` is the height of the size label, which must stay visible.
pub fn buttons_origin(
    selection: PointRect,
    buttons: (f64, f64),
    above: f64,
    screen: (f64, f64),
) -> (f64, f64) {
    const GAP: f64 = 8.0;
    let bottom = selection.y + selection.height;
    let y = if bottom + GAP + buttons.1 <= screen.1 {
        bottom + GAP
    } else if selection.y - above - GAP * 2.0 - buttons.1 >= 0.0 {
        selection.y - above - GAP * 2.0 - buttons.1
    } else {
        bottom - GAP - buttons.1
    };
    (
        (selection.x + selection.width - buttons.0)
            .min(screen.0 - buttons.0)
            .max(0.0),
        y.min(screen.1 - buttons.1).max(0.0),
    )
}

/// Puts the magnifier next to the pointer, on the side that has room.
pub fn magnifier_origin(pointer: (f64, f64), size: (f64, f64), screen: (f64, f64)) -> (f64, f64) {
    const GAP: f64 = 20.0;
    let place = |at: f64, size: f64, screen: f64| {
        if at + GAP + size <= screen {
            at + GAP
        } else {
            (at - GAP - size).max(0.0)
        }
    };
    (
        place(pointer.0, size.0, screen.0),
        place(pointer.1, size.1, screen.1),
    )
}

impl PixelRect {
    /// Moves the selection without leaving the picture.
    pub fn moved(self, x: i32, y: i32, picture: (u32, u32)) -> Self {
        Self {
            x: shift(self.x, x, 0, picture.0.saturating_sub(self.width)),
            y: shift(self.y, y, 0, picture.1.saturating_sub(self.height)),
            ..self
        }
    }

    /// Moves the right and bottom edges. The selection keeps at least one pixel.
    pub fn resized(self, x: i32, y: i32, picture: (u32, u32)) -> Self {
        Self {
            width: shift(self.width, x, 1, picture.0.saturating_sub(self.x).max(1)),
            height: shift(self.height, y, 1, picture.1.saturating_sub(self.y).max(1)),
            ..self
        }
    }

    /// The part of a rectangle in points that lies on the picture.
    pub fn from_points(rect: PointRect, scale: f64, picture: (u32, u32)) -> Option<Self> {
        from_drag(
            (rect.x, rect.y),
            (rect.x + rect.width, rect.y + rect.height),
            scale,
            picture,
        )
    }

    pub fn has(self, (x, y): (u32, u32)) -> bool {
        (self.x..self.x.saturating_add(self.width)).contains(&x)
            && (self.y..self.y.saturating_add(self.height)).contains(&y)
    }

    pub fn is_inside(self, (width, height): (u32, u32)) -> bool {
        self.x.saturating_add(self.width) <= width && self.y.saturating_add(self.height) <= height
    }

    pub fn whole((width, height): (u32, u32)) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

/// Moves a point, but never off the screen. It ends in the middle of a pixel, of which `scale` fit
/// into 1.
pub fn nudged(at: (f64, f64), by: (f64, f64), screen: (f64, f64), scale: f64) -> (f64, f64) {
    let place = |at: f64, by: f64, screen: f64| {
        let last = (screen * scale).ceil() - 1.0;
        let pixel = ((at + by) * scale).floor().min(last).max(0.0);
        (pixel + 0.5) / scale
    };
    (place(at.0, by.0, screen.0), place(at.1, by.1, screen.1))
}

fn shift(value: u32, by: i32, low: u32, high: u32) -> u32 {
    value.saturating_add_signed(by).clamp(low, high.max(low))
}

/// The frontmost rectangle under a point. `rects` is ordered from front to back.
pub fn topmost(rects: &[PointRect], at: (f64, f64)) -> Option<PointRect> {
    rects
        .iter()
        .find(|rect| {
            (rect.x..rect.x + rect.width).contains(&at.0)
                && (rect.y..rect.y + rect.height).contains(&at.1)
        })
        .copied()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_selection_always_stays_inside_the_picture(
            start in (-9e3f64..9e3, -9e3f64..9e3),
            end in (-9e3f64..9e3, -9e3f64..9e3),
            scale in 0.5f64..4.0,
            picture in (1u32..6000, 1u32..6000),
            steps in prop::collection::vec((any::<bool>(), any::<i32>(), -50i32..50), 0..20),
        ) {
            let Some(mut area) = from_drag(start, end, scale, picture) else {
                return Ok(());
            };
            let inside = |area: PixelRect| {
                area.width > 0
                    && area.height > 0
                    && area.x + area.width <= picture.0
                    && area.y + area.height <= picture.1
            };
            prop_assert!(inside(area));
            for (resize, x, y) in steps {
                let (width, height) = (area.width, area.height);
                area = if resize {
                    area.resized(x, y, picture)
                } else {
                    let moved = area.moved(x, y, picture);
                    prop_assert_eq!((moved.width, moved.height), (width, height));
                    moved
                };
                prop_assert!(inside(area));
            }
        }

        #[test]
        fn helpers_stay_on_the_screen(
            x in 0f64..900.0, y in 0f64..400.0, width in 1f64..1000.0, height in 1f64..500.0,
        ) {
            let screen = (1000.0, 500.0);
            let size = (300.0, 40.0);
            let selection = PointRect {
                x, y, width: width.min(1000.0 - x), height: height.min(500.0 - y),
            };
            for (left, top) in [
                buttons_origin(selection, size, 20.0, screen),
                magnifier_origin((x, y), size, screen),
            ] {
                prop_assert!(left >= 0.0 && left + size.0 <= screen.0);
                prop_assert!(top >= 0.0 && top + size.1 <= screen.1);
            }
        }
    }

    #[test]
    fn arrow_keys_go_from_pixel_to_pixel() {
        let screen = (100.0, 50.0);
        for scale in [1.0, 1.5, 2.0] {
            let step = 1.0 / scale;
            let pixel = |at: (f64, f64)| ((at.0 * scale) as i32, (at.1 * scale) as i32);
            let mut at = (10.0, 10.0);
            let first = pixel(at);
            for steps in 1..=20 {
                at = nudged(at, (step, 0.0), screen, scale);
                assert_eq!(pixel(at), (first.0 + steps, first.1));
            }
            at = nudged(at, (1e4, 1e4), screen, scale);
            assert_eq!(
                pixel(at),
                ((100.0 * scale) as i32 - 1, (50.0 * scale) as i32 - 1)
            );
            // Also from outside.
            assert_eq!(
                pixel(nudged((-1.0, -1.0), (0.0, 0.0), screen, scale)),
                (0, 0)
            );
        }
    }

    #[test]
    fn the_front_window_wins() {
        let rect = |x, width| PointRect {
            x,
            y: 0.0,
            width,
            height: 10.0,
        };
        let windows = [rect(5.0, 10.0), rect(0.0, 100.0)];
        assert_eq!(topmost(&windows, (6.0, 1.0)), Some(windows[0]));
        assert_eq!(topmost(&windows, (50.0, 1.0)), Some(windows[1]));
        assert_eq!(topmost(&windows, (50.0, 10.0)), None);
    }

    #[test]
    fn arrow_keys_stop_at_the_edges() {
        let area = PixelRect {
            x: 0,
            y: 5,
            width: 10,
            height: 10,
        };
        assert_eq!(area.moved(-1, 1, PICTURE), PixelRect { y: 6, ..area });
        assert_eq!(
            area.resized(-20, 1, PICTURE),
            PixelRect {
                width: 1,
                height: 11,
                ..area
            }
        );
        assert_eq!(area.moved(i32::MAX, 0, PICTURE).x, 5110);
    }

    const PICTURE: (u32, u32) = (5120, 1440);

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Option<PixelRect> {
        Some(PixelRect {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn every_drag_direction_gives_the_same_area() {
        let expected = rect(10, 20, 100, 50);
        for (start, end) in [
            ((10.0, 20.0), (110.0, 70.0)),
            ((110.0, 70.0), (10.0, 20.0)),
            ((110.0, 20.0), (10.0, 70.0)),
            ((10.0, 70.0), (110.0, 20.0)),
        ] {
            assert_eq!(from_drag(start, end, 1.0, PICTURE), expected);
        }
    }

    #[test]
    fn a_click_or_a_straight_line_selects_nothing() {
        assert_eq!(from_drag((5.0, 5.0), (5.0, 5.0), 1.0, PICTURE), None);
        assert_eq!(from_drag((5.0, 5.0), (90.0, 5.0), 1.0, PICTURE), None);
        assert_eq!(from_drag((5.0, 5.0), (5.0, 90.0), 2.0, PICTURE), None);
    }

    #[test]
    fn partly_covered_pixels_are_included() {
        assert_eq!(
            from_drag((10.4, 10.4), (12.1, 12.1), 1.0, PICTURE),
            rect(10, 10, 3, 3)
        );
    }

    #[test]
    fn points_become_pixels_on_dense_displays() {
        assert_eq!(
            from_drag((10.0, 10.0), (20.5, 30.0), 2.0, PICTURE),
            rect(20, 20, 21, 40)
        );
        assert_eq!(
            from_drag((10.0, 10.0), (20.0, 20.0), 1.5, PICTURE),
            rect(15, 15, 15, 15)
        );
    }

    #[test]
    fn a_drag_past_the_edges_stops_at_the_picture() {
        assert_eq!(
            from_drag((-50.0, -50.0), (9000.0, 9000.0), 1.0, PICTURE),
            rect(0, 0, 5120, 1440)
        );
        assert_eq!(
            from_drag((-50.0, -50.0), (-10.0, -10.0), 1.0, PICTURE),
            None
        );
        assert_eq!(
            from_drag((5000.0, 1400.0), (5119.99, 1439.99), 1.0, PICTURE),
            rect(5000, 1400, 120, 40)
        );
    }

    #[test]
    fn surroundings_and_selection_fill_the_screen_exactly() {
        let screen = (5120.0, 1440.0);
        let selection = PointRect {
            x: 100.0,
            y: 200.0,
            width: 300.0,
            height: 400.0,
        };
        let area = |r: PointRect| r.width * r.height;
        let around: f64 = surroundings(selection, screen).into_iter().map(area).sum();
        assert_eq!(
            around + area(selection),
            area(PointRect {
                x: 0.0,
                y: 0.0,
                width: screen.0,
                height: screen.1
            })
        );
    }

    #[test]
    fn the_label_stays_on_the_screen() {
        let screen = (1000.0, 500.0);
        let label = (90.0, 20.0);
        let at = |x, y, width, height| {
            label_origin(
                PointRect {
                    x,
                    y,
                    width,
                    height,
                },
                label,
                screen,
            )
        };
        assert_eq!(at(100.0, 100.0, 50.0, 50.0), (100.0, 74.0));
        assert_eq!(at(100.0, 0.0, 50.0, 50.0), (100.0, 6.0));
        assert_eq!(at(980.0, 100.0, 20.0, 50.0), (910.0, 74.0));
        assert_eq!(at(0.0, 0.0, 1000.0, 500.0), (0.0, 6.0));
    }

    #[test]
    fn the_label_text_is_in_pixels() {
        let selection = from_drag((0.0, 0.0), (50.0, 25.0), 2.0, PICTURE).unwrap();
        assert_eq!(selection.label(), "100 × 50");
        assert_eq!(selection.to_points(2.0).width, 50.0);
    }
}
