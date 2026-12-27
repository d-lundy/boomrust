//! Points, whole-pixel rectangles and the eight ways to turn and mirror a picture.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// A rectangle in whole pixels: left and top are inside, right and bottom are just outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn of_size(width: u32, height: u32) -> Self {
        Self::new(0, 0, width as i32, height as i32)
    }

    /// The smallest area that covers both points, including pixels covered only partly.
    pub fn around(a: Point, b: Point) -> Self {
        // `as` limits values that do not fit, and turns "not a number" into 0.
        Self::new(
            a.x.min(b.x).floor() as i32,
            a.y.min(b.y).floor() as i32,
            a.x.max(b.x).ceil() as i32,
            a.y.max(b.y).ceil() as i32,
        )
    }

    pub const fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub const fn width(self) -> u32 {
        if self.right > self.left {
            self.right.abs_diff(self.left)
        } else {
            0
        }
    }

    pub const fn height(self) -> u32 {
        if self.bottom > self.top {
            self.bottom.abs_diff(self.top)
        } else {
            0
        }
    }

    pub const fn size(self) -> (u32, u32) {
        (self.width(), self.height())
    }

    pub fn intersect(self, other: Self) -> Self {
        Self::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        )
    }

    pub fn touches(self, other: Self) -> bool {
        !self.intersect(other).is_empty()
    }

    pub fn union(self, other: Self) -> Self {
        Self::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    pub fn grow(self, by: i32) -> Self {
        Self::new(
            self.left.saturating_sub(by),
            self.top.saturating_sub(by),
            self.right.saturating_add(by),
            self.bottom.saturating_add(by),
        )
    }

    pub fn contains(self, at: Point) -> bool {
        at.x >= self.left as f32
            && at.x < self.right as f32
            && at.y >= self.top as f32
            && at.y < self.bottom as f32
    }

    pub fn corners(self) -> (Point, Point) {
        (
            point(self.left as f32, self.top as f32),
            point(self.right as f32, self.bottom as f32),
        )
    }
}

/// Width to height, for cutting a picture.
pub type Proportion = (u16, u16);

/// The largest area of exactly this shape, in the middle. It lies on its side if the picture
/// does. `None` if there is not enough space.
pub fn shaped_in_middle(shape: Proportion, within: Area) -> Option<Area> {
    let (width, height) = within.size();
    let (across, down) = turned_like(shape, height > width);
    let times = (width / across).min(height / down);
    let (width, height) = (across * times, down * times);
    let left = within.left + (within.width() - width) as i32 / 2;
    let top = within.top + (within.height() - height) as i32 / 2;
    (times > 0).then(|| Area::new(left, top, left + width as i32, top + height as i32))
}

/// The area of exactly this shape from `start` towards `to`, no larger than `within` allows.
/// A drag that is higher than wide turns the shape on its end.
pub fn shaped_drag(shape: Proportion, start: Point, to: Point, within: Area) -> Option<Area> {
    let (low, high) = within.corners();
    let start = point(
        start.x.round().clamp(low.x, high.x),
        start.y.round().clamp(low.y, high.y),
    );
    let (x, y) = (to.x - start.x, to.y - start.y);
    let (across, down) = turned_like(shape, y.abs() > x.abs());
    let (across, down) = (across as f32, down as f32);
    let space = |by: f32, at: f32, low: f32, high: f32| if by < 0.0 { at - low } else { high - at };
    let most = (space(x, start.x, low.x, high.x) / across)
        .min(space(y, start.y, low.y, high.y) / down)
        .floor();
    let times = (x.abs() / across).max(y.abs() / down).round().min(most);
    // Also when it is not a number.
    if times.is_nan() || times < 1.0 {
        return None;
    }
    let end = point(
        start.x + (across * times).copysign(x),
        start.y + (down * times).copysign(y),
    );
    Some(Area::around(start, end))
}

fn turned_like((width, height): Proportion, on_its_end: bool) -> (u32, u32) {
    let (long, short) = (width.max(height).max(1), width.min(height).max(1));
    if on_its_end {
        (short.into(), long.into())
    } else {
        (long.into(), short.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];
}

impl Area {
    pub fn middle_of(self, side: Side) -> Point {
        let (low, high) = self.corners();
        let middle = point(f32::midpoint(low.x, high.x), f32::midpoint(low.y, high.y));
        match side {
            Side::Left => point(low.x, middle.y),
            Side::Top => point(middle.x, low.y),
            Side::Right => point(high.x, middle.y),
            Side::Bottom => point(middle.x, high.y),
        }
    }

    /// The side that is this close to a point, if any.
    pub fn side_at(self, at: Point, slack: f32) -> Option<Side> {
        let (low, high) = self.corners();
        let across = (low.x..=high.x).contains(&at.x);
        let down = (low.y..=high.y).contains(&at.y);
        Side::ALL.into_iter().find(|side| match side {
            Side::Left => down && (at.x - low.x).abs() <= slack,
            Side::Top => across && (at.y - low.y).abs() <= slack,
            Side::Right => down && (at.x - high.x).abs() <= slack,
            Side::Bottom => across && (at.y - high.y).abs() <= slack,
        })
    }

    /// Moves one side, which stops one pixel before the other.
    pub fn with_side(self, side: Side, at: Point) -> Self {
        let (x, y) = (at.x.round() as i32, at.y.round() as i32);
        let mut area = self;
        match side {
            Side::Left => area.left = x.min(self.right - 1),
            Side::Top => area.top = y.min(self.bottom - 1),
            Side::Right => area.right = x.max(self.left + 1),
            Side::Bottom => area.bottom = y.max(self.top + 1),
        }
        area
    }

    /// Sides that are this close to those of `other` go there.
    pub fn snapped_to(self, other: Self, slack: f32) -> Self {
        let near = |a: i32, b: i32| if a.abs_diff(b) as f32 <= slack { b } else { a };
        let snapped = Self::new(
            near(self.left, other.left),
            near(self.top, other.top),
            near(self.right, other.right),
            near(self.bottom, other.bottom),
        );
        if snapped.is_empty() { self } else { snapped }
    }
}

/// One step of turning or mirroring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Right,
    Left,
    FlipHorizontal,
    FlipVertical,
}

impl Turn {
    /// Where a point of a `width` x `height` picture ends up.
    pub fn apply(self, at: Point, (width, height): (f32, f32)) -> Point {
        match self {
            Turn::Right => point(height - at.y, at.x),
            Turn::Left => point(at.y, width - at.x),
            Turn::FlipHorizontal => point(width - at.x, at.y),
            Turn::FlipVertical => point(at.x, height - at.y),
        }
    }

    pub fn swaps_sides(self) -> bool {
        matches!(self, Turn::Right | Turn::Left)
    }
}

/// Any combination of turns: mirror left to right if `mirrored`, then turn right
/// `quarters` times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Orientation {
    mirrored: bool,
    quarters: u8,
}

impl Orientation {
    pub fn then(self, turn: Turn) -> Self {
        let Self { mirrored, quarters } = self;
        match turn {
            Turn::Right => Self {
                mirrored,
                quarters: (quarters + 1) % 4,
            },
            Turn::Left => Self {
                mirrored,
                quarters: (quarters + 3) % 4,
            },
            // Mirroring after turning is the same as mirroring first and turning the other way.
            Turn::FlipHorizontal => Self {
                mirrored: !mirrored,
                quarters: (4 - quarters) % 4,
            },
            Turn::FlipVertical => Self {
                mirrored: !mirrored,
                quarters: (6 - quarters) % 4,
            },
        }
    }

    pub fn swaps_sides(self) -> bool {
        self.quarters % 2 == 1
    }

    /// The steps that lead back to the picture as it was.
    pub fn steps_back(self) -> Vec<Turn> {
        let mut steps = vec![Turn::Left; self.quarters.into()];
        steps.extend(self.mirrored.then_some(Turn::FlipHorizontal));
        steps
    }

    /// The size of a picture after this orientation is applied.
    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.swaps_sides() {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Where a point of a `width` x `height` picture ends up.
    pub fn point(self, at: Point, (width, height): (f32, f32)) -> Point {
        let mut at = at;
        let mut size = (width, height);
        if self.mirrored {
            at = Turn::FlipHorizontal.apply(at, size);
        }
        for _ in 0..self.quarters {
            at = Turn::Right.apply(at, size);
            size = (size.1, size.0);
        }
        at
    }

    /// The point that `point` moves to `at`.
    pub fn point_before(self, at: Point, (width, height): (f32, f32)) -> Point {
        let mut at = at;
        let mut size = if self.swaps_sides() {
            (height, width)
        } else {
            (width, height)
        };
        for _ in 0..self.quarters {
            at = Turn::Left.apply(at, size);
            size = (size.1, size.0);
        }
        if self.mirrored {
            at = Turn::FlipHorizontal.apply(at, size);
        }
        at
    }

    /// Reorders RGBA pixels.
    pub fn apply(self, pixels: &[u8], (width, height): (u32, u32)) -> Vec<u8> {
        if self == Self::default() {
            return pixels.to_vec();
        }
        let (from_width, from_height) = (width as usize, height as usize);
        let (to_width, to_height) = self.size((width, height));
        let mut out = Vec::with_capacity(pixels.len());
        for y in 0..to_height as usize {
            for x in 0..to_width as usize {
                // Undo the turn to find the source pixel.
                let (from_x, from_y) = match self.quarters {
                    0 => (x, y),
                    1 => (y, from_height - 1 - x),
                    2 => (from_width - 1 - x, from_height - 1 - y),
                    _ => (from_width - 1 - y, x),
                };
                let from_x = if self.mirrored {
                    from_width - 1 - from_x
                } else {
                    from_x
                };
                let at = (from_y * from_width + from_x) * 4;
                out.extend_from_slice(&pixels[at..at + 4]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn turns() -> impl Strategy<Value = Vec<Turn>> {
        prop::collection::vec(
            prop::sample::select(vec![
                Turn::Right,
                Turn::Left,
                Turn::FlipHorizontal,
                Turn::FlipVertical,
            ]),
            0..12,
        )
    }

    proptest! {
        /// Turning pixels and turning points must agree, for any series of turns.
        #[test]
        fn pixels_and_points_turn_alike(turns in turns(), width in 1u32..6, height in 1u32..6) {
            let source: Vec<u8> = (0..width * height).flat_map(|n| [n as u8, 0, 0, 255]).collect();
            let orientation = turns.iter().fold(Orientation::default(), |o, t| o.then(*t));
            let turned = orientation.apply(&source, (width, height));
            let back = orientation.steps_back().into_iter().fold(orientation, |o, t| o.then(t));
            prop_assert_eq!(back, Orientation::default());
            let (new_width, _) = orientation.size((width, height));
            for y in 0..height {
                for x in 0..width {
                    let mut at = point(x as f32 + 0.5, y as f32 + 0.5);
                    let mut size = (width as f32, height as f32);
                    for turn in &turns {
                        at = turn.apply(at, size);
                        if turn.swaps_sides() {
                            size = (size.1, size.0);
                        }
                    }
                    let from = point(x as f32 + 0.5, y as f32 + 0.5);
                    let whole = (width as f32, height as f32);
                    prop_assert_eq!(orientation.point(from, whole), at);
                    prop_assert_eq!(orientation.point_before(at, whole), from);
                    let index = (at.y as u32 * new_width + at.x as u32) as usize * 4;
                    prop_assert_eq!(turned[index], (y * width + x) as u8);
                }
            }
        }
    }

    proptest! {
        #[test]
        fn a_fixed_shape_is_exact_and_stays_inside(
            shape in prop::sample::select(vec![(1u16, 1u16), (4, 3), (3, 2), (16, 9)]),
            start in (-90.0f32..190.0, -90.0f32..190.0),
            to in (-90.0f32..190.0, -90.0f32..190.0),
            left in -50i32..50,
            size in (1i32..150, 1i32..150),
        ) {
            let within = Area::new(left, -left, left + size.0, -left + size.1);
            let (start, to) = (point(start.0, start.1), point(to.0, to.1));
            let areas = [shaped_drag(shape, start, to, within), shaped_in_middle(shape, within)];
            for area in areas.into_iter().flatten() {
                prop_assert_eq!(area.intersect(within), area);
                let (long, short) = (area.width().max(area.height()), area.width().min(area.height()));
                prop_assert!(short > 0);
                prop_assert_eq!(long * u32::from(shape.1), short * u32::from(shape.0));
            }
        }
    }

    #[test]
    fn wild_numbers_do_not_overflow() {
        let area = Area::around(
            point(f32::NEG_INFINITY, f32::NAN),
            point(f32::INFINITY, 1e30),
        );
        assert!(area.width() > 0);
        assert!(!area.grow(10).is_empty());
        let nowhere = point(f32::NAN, f32::INFINITY);
        for (a, b) in [(nowhere, point(1.0, 1.0)), (point(1.0, 1.0), nowhere)] {
            let _ = shaped_drag((16, 9), a, b, Area::of_size(9, 9));
        }
    }
}
