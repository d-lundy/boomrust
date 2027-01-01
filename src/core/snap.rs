//! Where a window goes when the user snaps it, and where it was before.

use super::selection::PointRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    /// Everything that the panels of the desktop leave free.
    Full,
    /// In the middle, as large as it is.
    Center,
    /// Where it was before.
    Back,
}

impl Place {
    pub const COUNT: usize = 11;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
        Self::Full,
        Self::Center,
        Self::Back,
    ];

    /// The word for it on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
            Self::Full => "full",
            Self::Center => "center",
            Self::Back => "back",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.key() == key)
    }

    /// The part of a display that belongs to it.
    pub fn part(self, area: PointRect) -> PointRect {
        // Whole units, and no gap between two halves.
        let (left, top) = ((area.width / 2.0).floor(), (area.height / 2.0).floor());
        let (x, width) = match self {
            Self::Left | Self::TopLeft | Self::BottomLeft => (0.0, left),
            Self::Right | Self::TopRight | Self::BottomRight => (left, area.width - left),
            _ => (0.0, area.width),
        };
        let (y, height) = match self {
            Self::Top | Self::TopLeft | Self::TopRight => (0.0, top),
            Self::Bottom | Self::BottomLeft | Self::BottomRight => (top, area.height - top),
            _ => (0.0, area.height),
        };
        PointRect {
            x: area.x + x,
            y: area.y + y,
            width,
            height,
        }
    }
}

/// In the middle of `part`, but not over the edges of `area` if there is room.
fn middle(size: (f64, f64), part: PointRect, area: PointRect) -> PointRect {
    let (width, height) = (size.0.min(area.width), size.1.min(area.height));
    inside(
        PointRect {
            x: (part.x + (part.width - width) / 2.0).round(),
            y: (part.y + (part.height - height) / 2.0).round(),
            width,
            height,
        },
        area,
    )
}

/// The same size, moved so that it doesn't leave the area. If it is larger, its top left stays there.
pub fn inside(frame: PointRect, area: PointRect) -> PointRect {
    let within = |at: f64, size: f64, start: f64, room: f64| at.min(start + room - size).max(start);
    PointRect {
        x: within(frame.x, frame.width, area.x, area.width),
        y: within(frame.y, frame.height, area.y, area.height),
        ..frame
    }
}

/// Whether the user would call it the same place. Some programs round their size.
pub fn is_near(one: PointRect, other: PointRect) -> bool {
    let off = [
        one.x - other.x,
        one.y - other.y,
        one.width - other.width,
        one.height - other.height,
    ];
    off.iter().all(|off| off.abs() <= 2.0)
}

/// A window of another program.
#[derive(Clone, Debug)]
pub struct Window<I> {
    pub id: I,
    pub frame: PointRect,
    pub is_sizable: bool,
    pub is_maximized: bool,
}

/// Where a window has to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub frame: PointRect,
    /// The free part of the display. `None` if it goes back, wherever that is.
    pub area: Option<PointRect>,
    pub is_maximized: bool,
}

struct Move<I> {
    id: I,
    before: PointRect,
    was_maximized: bool,
    after: PointRect,
    place: Place,
}

/// The windows that were moved last, so that they can go back. It holds nothing else about them.
pub struct Moves<I>(Vec<Move<I>>);

impl<I> Default for Moves<I> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// Nobody remembers more of them.
const KEPT: usize = 50;

impl<I: PartialEq + Clone> Moves<I> {
    /// `areas` are the free parts of the displays, which must not be empty. `None` if there is no way back.
    pub fn target(&self, window: &Window<I>, place: Place, areas: &[PointRect]) -> Option<Target> {
        let known = self.0.iter().find(|known| known.id == window.id);
        if place == Place::Back {
            return known.map(|known| Target {
                frame: known.before,
                area: None,
                is_maximized: known.was_maximized,
            });
        }
        let mut at = most_of(window.frame, areas);
        // The same keys again take it to the next display.
        if known.is_some_and(|known| known.place == place && is_near(known.after, window.frame)) {
            at = (at + 1) % areas.len();
        }
        let area = *areas.get(at)?;
        let part = place.part(area);
        let size = (window.frame.width, window.frame.height);
        let frame = if place == Place::Center || !window.is_sizable {
            middle(size, part, area)
        } else {
            part
        };
        Some(Target {
            // The program decides about the size of such a window.
            frame: if window.is_sizable {
                frame
            } else {
                PointRect {
                    width: size.0,
                    height: size.1,
                    ..frame
                }
            },
            area: Some(area),
            is_maximized: false,
        })
    }

    /// `after` is where the window really went.
    pub fn remember(&mut self, window: &Window<I>, place: Place, after: PointRect) {
        let at = self.0.iter().position(|known| known.id == window.id);
        let known = at.map(|at| self.0.remove(at));
        if place == Place::Back {
            return;
        }
        // Several in a row go back to where the first one began, but only as long as the user did
        // not move the window in between.
        let known = known.filter(|known| is_near(known.after, window.frame));
        let (before, was_maximized) = known.map_or((window.frame, window.is_maximized), |known| {
            (known.before, known.was_maximized)
        });
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push(Move {
            id: window.id.clone(),
            before,
            was_maximized,
            after,
            place,
        });
    }
}

/// The number of the display that shows most of the window.
fn most_of(window: PointRect, areas: &[PointRect]) -> usize {
    let shown = |area: &PointRect| {
        let part = |a: f64, size: f64, b: f64, room: f64| (a + size).min(b + room) - a.max(b);
        let width = part(window.x, window.width, area.x, area.width);
        let height = part(window.y, window.height, area.y, area.height);
        width.max(0.0) * height.max(0.0)
    };
    let mut best = (0, 0.0);
    for (at, area) in areas.iter().enumerate() {
        let shown = shown(area);
        if shown > best.1 {
            best = (at, shown);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PointRect {
        PointRect {
            x,
            y,
            width,
            height,
        }
    }

    fn window(frame: PointRect) -> Window<u32> {
        Window {
            id: 1,
            frame,
            is_sizable: true,
            is_maximized: false,
        }
    }

    const FREE: PointRect = PointRect {
        x: 0.0,
        y: 25.0,
        width: 1281.0,
        height: 775.0,
    };
    const NEXT: PointRect = PointRect {
        x: 1281.0,
        y: -200.0,
        width: 1000.0,
        height: 2000.0,
    };

    #[test]
    fn every_place_has_its_part() {
        let moves = Moves::default();
        let start = window(rect(100.0, 100.0, 401.0, 300.0));
        let frame = |place| moves.target(&start, place, &[FREE]).unwrap().frame;
        assert_eq!(frame(Place::Left), rect(0.0, 25.0, 640.0, 775.0));
        assert_eq!(frame(Place::Right), rect(640.0, 25.0, 641.0, 775.0));
        assert_eq!(frame(Place::Top), rect(0.0, 25.0, 1281.0, 387.0));
        assert_eq!(frame(Place::Bottom), rect(0.0, 412.0, 1281.0, 388.0));
        assert_eq!(frame(Place::TopLeft), rect(0.0, 25.0, 640.0, 387.0));
        assert_eq!(frame(Place::TopRight), rect(640.0, 25.0, 641.0, 387.0));
        assert_eq!(frame(Place::BottomLeft), rect(0.0, 412.0, 640.0, 388.0));
        assert_eq!(frame(Place::BottomRight), rect(640.0, 412.0, 641.0, 388.0));
        assert_eq!(frame(Place::Full), FREE);
        assert_eq!(frame(Place::Center), rect(440.0, 263.0, 401.0, 300.0));
        assert_eq!(moves.target(&start, Place::Back, &[FREE]), None);
    }

    #[test]
    fn a_window_with_a_fixed_size_keeps_it() {
        let moves = Moves::default();
        let mut fixed = window(rect(100.0, 100.0, 400.0, 300.0));
        fixed.is_sizable = false;
        let frame = |fixed: &Window<u32>, place| moves.target(fixed, place, &[FREE]).unwrap().frame;
        assert_eq!(frame(&fixed, Place::Left), rect(120.0, 263.0, 400.0, 300.0));
        // It may be larger than its part, or than everything.
        fixed.frame = rect(0.0, 0.0, 900.0, 300.0);
        assert_eq!(frame(&fixed, Place::Right).x, 381.0);
        fixed.frame = rect(0.0, 0.0, 3000.0, 2000.0);
        assert_eq!(frame(&fixed, Place::Right), rect(0.0, 25.0, 3000.0, 2000.0));
    }

    #[test]
    fn the_same_keys_again_go_to_the_next_display() {
        let mut moves = Moves::default();
        let areas = [FREE, NEXT];
        let mut now = window(rect(700.0, 100.0, 400.0, 300.0));
        for area in [FREE, NEXT, FREE] {
            let target = moves.target(&now, Place::Left, &areas).unwrap();
            assert_eq!(
                (target.frame, target.area),
                (Place::Left.part(area), Some(area))
            );
            // Some programs only have certain sizes.
            let mut after = target.frame;
            after.width -= 9.0;
            moves.remember(&now, Place::Left, after);
            now.frame = after;
        }
        // Others keep the display, also with one display and after the user moved it.
        let right = moves.target(&now, Place::Right, &areas).unwrap();
        assert_eq!(right.area, Some(FREE));
        let same = moves.target(&now, Place::Left, &[FREE]).unwrap();
        assert_eq!(same.area, Some(FREE));
        now.frame.x += 50.0;
        let again = moves.target(&now, Place::Left, &areas).unwrap();
        assert_eq!(again.area, Some(FREE));
    }

    #[test]
    fn a_window_goes_back_to_where_the_first_one_began() {
        let mut moves = Moves::default();
        let start = rect(100.0, 100.0, 400.0, 300.0);
        let mut now = window(start);
        now.is_maximized = true;
        for place in [Place::Left, Place::Top, Place::Full] {
            let frame = moves.target(&now, place, &[FREE]).unwrap().frame;
            moves.remember(&now, place, frame);
            now.frame = frame;
            now.is_maximized = false;
        }
        let back = moves.target(&now, Place::Back, &[FREE]).unwrap();
        assert_eq!(
            (back.frame, back.area, back.is_maximized),
            (start, None, true)
        );
        moves.remember(&now, Place::Back, start);
        assert_eq!(moves.target(&now, Place::Back, &[FREE]), None);
        // After the user has moved it, that is where it goes back to.
        now.frame = start;
        moves.remember(&now, Place::Left, Place::Left.part(FREE));
        let own = rect(300.0, 300.0, 500.0, 200.0);
        now.frame = own;
        moves.remember(&now, Place::Right, Place::Right.part(FREE));
        assert_eq!(moves.target(&now, Place::Back, &[FREE]).unwrap().frame, own);
    }

    #[test]
    fn only_the_last_windows_are_kept() {
        let mut moves = Moves::default();
        for id in 0..KEPT as u32 + 5 {
            let one = Window { id, ..window(FREE) };
            moves.remember(&one, Place::Left, FREE);
        }
        assert_eq!((moves.0.len(), moves.0[0].id), (KEPT, 5));
    }

    #[test]
    fn keys_are_read_back() {
        for place in Place::ALL {
            assert_eq!(Place::from_key(place.key()), Some(place));
        }
        assert_eq!(Place::from_key("LEFT"), None);
    }

    proptest! {
        #[test]
        fn a_window_never_leaves_the_display(
            x in -5000.0..5000.0f64, y in -5000.0..5000.0f64,
            width in 1.0..9000.0f64, height in 1.0..9000.0f64,
            place in 0..Place::COUNT - 1, is_sizable: bool, second: bool,
        ) {
            let one = Window { is_sizable, ..window(rect(x, y, width, height)) };
            let areas = if second { &[FREE, NEXT][..] } else { &[FREE] };
            let target = Moves::default().target(&one, Place::ALL[place], areas).unwrap();
            let (frame, area) = (target.frame, target.area.unwrap());
            prop_assert!(frame.x >= area.x && frame.y >= area.y);
            if is_sizable {
                prop_assert!(frame.x + frame.width <= area.x + area.width + 0.001);
                prop_assert!(frame.y + frame.height <= area.y + area.height + 0.001);
            } else {
                prop_assert_eq!((frame.width, frame.height), (width, height));
            }
        }
    }
}
