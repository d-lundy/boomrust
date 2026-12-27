//! What the editor edits: a picture that never changes, and a list of things on top of it.

use std::sync::Arc;

use super::{
    frame::Frame,
    geometry::{Area, Orientation, Point, Turn, point},
    picture::{Picture, byte_size},
    style::{HIGHLIGHT, Heads, Style},
};

pub type ItemId = u64;
pub type Color = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Solid,
    Blur,
    Pixelate,
}

/// What letters look like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    /// `None` is the system's own font.
    pub family: Option<Arc<str>>,
    pub is_bold: bool,
    pub is_italic: bool,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            family: None,
            is_bold: true,
            is_italic: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Pen {
        points: Arc<Vec<Point>>,
    },
    Highlighter {
        points: Arc<Vec<Point>>,
    },
    /// Also a plain line, if its style says so.
    Arrow {
        from: Point,
        to: Point,
        /// Where the middle of a bent one is.
        bend: Option<Point>,
    },
    Rectangle {
        from: Point,
        to: Point,
    },
    Ellipse {
        from: Point,
        to: Point,
    },
    /// A number in a circle. The item's size is how wide the circle is.
    Marker {
        at: Point,
        number: u32,
    },
    /// Everything outside of all spotlights is dimmed.
    Spotlight {
        area: Area,
    },
    /// Another picture on top.
    Image {
        from: Point,
        to: Point,
        picture: Arc<Picture>,
        turned: Orientation,
    },
    Text {
        /// The top left corner, after turning.
        at: Point,
        text: Arc<str>,
        /// The size of the text before turning, in pixels.
        size: (f32, f32),
        turned: Orientation,
        font: Font,
    },
    Hide {
        area: Area,
        cover: Cover,
        /// Hides everything around the area instead.
        outside: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub shape: Shape,
    pub color: Color,
    /// Line width, text height or cover strength, depending on the shape.
    pub size: f32,
    pub style: Style,
}

/// A point on a selected item that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    /// Bends an arrow or a line.
    Middle,
    End,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Item {
    /// Whether this is a line without the tip of an arrow.
    pub fn is_plain_line(&self) -> bool {
        matches!(self.shape, Shape::Arrow { .. }) && self.style.heads == Heads::None
    }

    fn points_mut(&mut self) -> Option<&mut Vec<Point>> {
        match &mut self.shape {
            Shape::Pen { points } | Shape::Highlighter { points } => Some(Arc::make_mut(points)),
            _ => None,
        }
    }

    fn map(&mut self, f: impl Fn(Point) -> Point) {
        match &mut self.shape {
            Shape::Pen { points } | Shape::Highlighter { points } => {
                for at in Arc::make_mut(points) {
                    *at = f(*at);
                }
            }
            Shape::Arrow { from, to, bend } => {
                (*from, *to, *bend) = (f(*from), f(*to), bend.map(&f));
            }
            Shape::Rectangle { from, to }
            | Shape::Ellipse { from, to }
            | Shape::Image { from, to, .. } => {
                (*from, *to) = (f(*from), f(*to));
            }
            Shape::Text {
                at, size, turned, ..
            } => {
                let (width, height) = turned_size(*size, *turned);
                let (a, b) = (f(*at), f(point(at.x + width, at.y + height)));
                *at = point(a.x.min(b.x), a.y.min(b.y));
            }
            Shape::Marker { at, .. } => *at = f(*at),
            Shape::Hide { area, .. } | Shape::Spotlight { area } => {
                let (a, b) = area.corners();
                *area = Area::around(f(a), f(b));
            }
        }
    }

    pub fn move_by(&mut self, x: f32, y: f32) {
        self.map(|at| point(at.x + x, at.y + y));
    }

    /// The box around the item, without the width of its lines.
    pub fn bounds(&self) -> (Point, Point) {
        let around = |a: Point, b: Point| {
            (
                point(a.x.min(b.x), a.y.min(b.y)),
                point(a.x.max(b.x), a.y.max(b.y)),
            )
        };
        match &self.shape {
            Shape::Pen { points } | Shape::Highlighter { points } => box_around(points),
            Shape::Arrow { from, to, bend } => box_around(&curve(*from, *to, *bend)),
            Shape::Rectangle { from, to }
            | Shape::Ellipse { from, to }
            | Shape::Image { from, to, .. } => around(*from, *to),
            Shape::Marker { at, .. } => {
                let half = self.size / 2.0;
                (
                    point(at.x - half, at.y - half),
                    point(at.x + half, at.y + half),
                )
            }
            Shape::Text {
                at, size, turned, ..
            } => {
                let (width, height) = turned_size(*size, *turned);
                (*at, point(at.x + width, at.y + height))
            }
            Shape::Hide { area, .. } | Shape::Spotlight { area } => area.corners(),
        }
    }

    pub fn handles(&self) -> Vec<(Handle, Point)> {
        if let Shape::Arrow { from, to, bend } = self.shape {
            let middle = bend.unwrap_or(halfway(from, to));
            return vec![
                (Handle::Start, from),
                (Handle::End, to),
                (Handle::Middle, middle),
            ];
        }
        let (low, high) = self.bounds();
        vec![
            (Handle::TopLeft, low),
            (Handle::TopRight, point(high.x, low.y)),
            (Handle::BottomLeft, point(low.x, high.y)),
            (Handle::BottomRight, high),
        ]
    }

    /// Moves one handle and keeps the opposite one in place. Text, markers and images keep
    /// their proportions. Text also needs its new size measured again afterwards.
    pub fn resize(&mut self, handle: Handle, to: Point) {
        if let Shape::Arrow {
            from,
            to: tip,
            bend,
        } = &mut self.shape
        {
            // Close to the straight line, it snaps back.
            const STRAIGHT: f32 = 4.0;
            let before = halfway(*from, *tip);
            match handle {
                Handle::Start => *from = to,
                Handle::Middle => {
                    *bend = (distance(to, *from, *tip) > STRAIGHT).then_some(to);
                    return;
                }
                _ => *tip = to,
            }
            // The bend goes along with the middle.
            let after = halfway(*from, *tip);
            if let Some(at) = bend {
                *at = point(at.x + after.x - before.x, at.y + after.y - before.y);
            }
            return;
        }
        let (low, high) = self.bounds();
        let (left, top) = match handle {
            Handle::TopLeft | Handle::Start => (true, true),
            Handle::TopRight => (false, true),
            Handle::BottomLeft => (true, false),
            Handle::BottomRight | Handle::End | Handle::Middle => (false, false),
        };
        // Never smaller than one pixel, and never turned inside out.
        let new_low = point(
            if left { to.x.min(high.x - 1.0) } else { low.x },
            if top { to.y.min(high.y - 1.0) } else { low.y },
        );
        let new_high = point(
            if left { high.x } else { to.x.max(low.x + 1.0) },
            if top { high.y } else { to.y.max(low.y + 1.0) },
        );
        if let Shape::Text { at, size, .. } = &mut self.shape {
            let factor = ((new_high.y - new_low.y) / (high.y - low.y).max(1.0))
                .clamp(MIN_TEXT / self.size, (MAX_TEXT / self.size).max(1.0));
            self.size *= factor;
            *size = (size.0 * factor, size.1 * factor);
            let (width, height) = ((high.x - low.x) * factor, (high.y - low.y) * factor);
            *at = point(
                if left { high.x - width } else { low.x },
                if top { high.y - height } else { low.y },
            );
            return;
        }
        // The larger change counts, and the corner across stays where it is.
        let (old_width, old_height) = (high.x - low.x, high.y - low.y);
        let factor = ((new_high.x - new_low.x) / old_width.max(1.0))
            .max((new_high.y - new_low.y) / old_height.max(1.0));
        let corners = |factor: f32| {
            let (width, height) = (old_width * factor, old_height * factor);
            let corner = point(
                if left { high.x - width } else { low.x },
                if top { high.y - height } else { low.y },
            );
            (corner, point(corner.x + width, corner.y + height))
        };
        if let Shape::Marker { at, .. } = &mut self.shape {
            let factor = factor.clamp(MIN_MARKER / self.size, (MAX_MARKER / self.size).max(1.0));
            let (low, high) = corners(factor);
            *at = point(f32::midpoint(low.x, high.x), f32::midpoint(low.y, high.y));
            self.size *= factor;
            return;
        }
        if let Shape::Image { from, to, .. } = &mut self.shape {
            (*from, *to) = corners(factor);
            return;
        }
        let scale = |value: f32, from: (f32, f32), to: (f32, f32)| {
            if (from.1 - from.0).abs() < f32::EPSILON {
                to.0
            } else {
                to.0 + (value - from.0) / (from.1 - from.0) * (to.1 - to.0)
            }
        };
        self.map(|at| {
            point(
                scale(at.x, (low.x, high.x), (new_low.x, new_high.x)),
                scale(at.y, (low.y, high.y), (new_low.y, new_high.y)),
            )
        });
    }

    /// Whether a click at this point should select the item.
    pub fn is_hit(&self, at: Point, slack: f32) -> bool {
        let reach = slack + self.size / 2.0;
        if self.style.is_filled
            && matches!(self.shape, Shape::Rectangle { .. } | Shape::Ellipse { .. })
        {
            let (low, high) = self.bounds();
            let (x, y) = (
                (at.x - f32::midpoint(low.x, high.x)).abs(),
                (at.y - f32::midpoint(low.y, high.y)).abs(),
            );
            let (a, b) = (
                (high.x - low.x) / 2.0 + reach,
                (high.y - low.y) / 2.0 + reach,
            );
            return match self.shape {
                Shape::Rectangle { .. } => x <= a && y <= b,
                _ => (x / a).powi(2) + (y / b).powi(2) <= 1.0,
            };
        }
        match &self.shape {
            Shape::Pen { points } | Shape::Highlighter { points } => match points.as_slice() {
                [only] => distance(at, *only, *only) <= reach,
                points => points
                    .windows(2)
                    .any(|line| distance(at, line[0], line[1]) <= reach),
            },
            Shape::Arrow { from, to, bend } => curve(*from, *to, *bend)
                .windows(2)
                .any(|line| distance(at, line[0], line[1]) <= reach),
            Shape::Rectangle { .. } => {
                let (low, high) = self.bounds();
                let (b, c) = (point(high.x, low.y), point(low.x, high.y));
                [(low, b), (b, high), (high, c), (c, low)]
                    .iter()
                    .any(|(from, to)| distance(at, *from, *to) <= reach)
            }
            Shape::Ellipse { .. } => {
                let (low, high) = self.bounds();
                let middle = point(f32::midpoint(low.x, high.x), f32::midpoint(low.y, high.y));
                let (a, b) = ((high.x - low.x) / 2.0, (high.y - low.y) / 2.0);
                let (x, y) = (at.x - middle.x, at.y - middle.y);
                // Between an ellipse that is a little larger and one that is a little smaller.
                let inside =
                    |a: f32, b: f32| a > 0.0 && b > 0.0 && (x / a).powi(2) + (y / b).powi(2) <= 1.0;
                inside(a + reach, b + reach) && !inside(a - reach, b - reach)
            }
            // The inside stays free, because other items belong there.
            Shape::Spotlight { area }
            | Shape::Hide {
                area,
                outside: true,
                ..
            } => {
                let (low, high) = area.corners();
                let (b, c) = (point(high.x, low.y), point(low.x, high.y));
                [(low, b), (b, high), (high, c), (c, low)]
                    .iter()
                    .any(|(from, to)| distance(at, *from, *to) <= slack.max(1.0))
            }
            Shape::Marker { at: middle, .. } => (at.x - middle.x).hypot(at.y - middle.y) <= reach,
            Shape::Text { .. } | Shape::Hide { .. } | Shape::Image { .. } => {
                let (low, high) = self.bounds();
                at.x >= low.x - slack
                    && at.x <= high.x + slack
                    && at.y >= low.y - slack
                    && at.y <= high.y + slack
            }
        }
    }

    fn turn(&mut self, turn: Turn, picture: (f32, f32)) {
        self.map(|at| turn.apply(at, picture));
        if let Shape::Text { turned, .. } | Shape::Image { turned, .. } = &mut self.shape {
            *turned = turned.then(turn);
        }
    }
}

fn can_be_saved(area: Area, frame: Option<Frame>) -> bool {
    let (width, height) = area.size();
    byte_size(width, height).is_ok() && frame.is_none_or(|frame| frame.fits(area))
}

pub const MIN_TEXT: f32 = 6.0;
pub const MAX_TEXT: f32 = 1000.0;
pub const MIN_MARKER: f32 = 12.0;
/// The largest number that fits in a marker.
pub const MAX_NUMBER: u32 = 9999;
const MAX_MARKER: f32 = 400.0;

pub fn turned_size(size: (f32, f32), turned: Orientation) -> (f32, f32) {
    if turned.swaps_sides() {
        (size.1, size.0)
    } else {
        size
    }
}

pub(super) fn halfway(a: Point, b: Point) -> Point {
    point(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y))
}

/// The points along a line, which goes through `bend` in its middle.
pub(super) fn curve(from: Point, to: Point, bend: Option<Point>) -> Vec<Point> {
    const STEPS: u8 = 32;
    let Some(bend) = bend else {
        return vec![from, to];
    };
    let middle = halfway(from, to);
    // The curve is pulled towards this point, and gets half as far.
    let pull = point(2.0 * bend.x - middle.x, 2.0 * bend.y - middle.y);
    (0..=STEPS)
        .map(|step| {
            let t = f32::from(step) / f32::from(STEPS);
            let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            point(
                a * from.x + b * pull.x + c * to.x,
                a * from.y + b * pull.y + c * to.y,
            )
        })
        .collect()
}

fn box_around(points: &[Point]) -> (Point, Point) {
    let first = points.first().copied().unwrap_or_default();
    points.iter().fold((first, first), |(low, high), at| {
        (
            point(low.x.min(at.x), low.y.min(at.y)),
            point(high.x.max(at.x), high.y.max(at.y)),
        )
    })
}

fn distance(at: Point, from: Point, to: Point) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        (((at.x - from.x) * dx + (at.y - from.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at.x - from.x - along * dx).hypot(at.y - from.y - along * dy)
}

/// Everything that undo brings back.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub items: Vec<Arc<Item>>,
    /// The visible part, in pixels of the turned picture.
    pub crop: Area,
    pub turned: Orientation,
    pub frame: Option<Frame>,
}

/// Where to move an item in the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Forward,
    Backward,
}

pub struct Document {
    source: Arc<Picture>,
    /// The source after turning, kept because turning a large picture takes a while.
    base: Arc<Picture>,
    base_turned: Orientation,
    state: State,
    /// The state before a change that is still going on, such as a drag.
    before: Option<State>,
    undo: Vec<State>,
    redo: Vec<State>,
    saved: State,
    next_id: ItemId,
}

impl Document {
    pub fn new(picture: Picture) -> Self {
        let source = Arc::new(picture);
        let state = State {
            items: Vec::new(),
            crop: source.area(),
            turned: Orientation::default(),
            frame: None,
        };
        Self {
            base: source.clone(),
            base_turned: Orientation::default(),
            source,
            saved: state.clone(),
            state,
            before: None,
            undo: Vec::new(),
            redo: Vec::new(),
            next_id: 1,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn base(&self) -> &Arc<Picture> {
        &self.base
    }

    pub fn item(&self, id: ItemId) -> Option<&Arc<Item>> {
        self.state.items.iter().find(|item| item.id == id)
    }

    /// The topmost item at a point.
    pub fn item_at(&self, at: Point, slack: f32) -> Option<ItemId> {
        self.state
            .items
            .iter()
            .rev()
            .find(|item| item.is_hit(at, slack))
            .map(|item| item.id)
    }

    /// Starts a change made of many small steps. It becomes one undo step at `commit`.
    pub fn begin(&mut self) {
        if self.before.is_none() {
            self.before = Some(self.state.clone());
        }
    }

    pub fn commit(&mut self) {
        self.fit_images();
        if let Some(before) = self.before.take()
            && before != self.state
        {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    /// The whole picture without a crop: the original, and images that reach past its edge.
    fn whole(&self, state: &State) -> Area {
        let images = state
            .items
            .iter()
            .filter(|item| matches!(item.shape, Shape::Image { .. }))
            .map(|item| {
                let (low, high) = item.bounds();
                Area::around(low, high)
            });
        images.fold(self.base.area(), |whole, image| {
            let larger = whole.union(image);
            if can_be_saved(larger, state.frame) {
                larger
            } else {
                whole
            }
        })
    }

    /// The picture grows when an added image reaches past its edge, and shrinks again when the
    /// image goes back. If the user has cropped it, it only grows.
    fn fit_images(&mut self) {
        let Some(before) = &self.before else {
            return;
        };
        if before.crop != self.state.crop || before.turned != self.state.turned {
            return;
        }
        let is_image = |item: &&Arc<Item>| matches!(item.shape, Shape::Image { .. });
        let images =
            |state: &State| -> Vec<_> { state.items.iter().filter(is_image).cloned().collect() };
        let (old, new) = (images(before), images(&self.state));
        if old == new {
            return;
        }
        if before.crop == self.whole(before) {
            self.state.crop = self.whole(&self.state);
            return;
        }
        for image in new.iter().filter(|image| !old.contains(image)) {
            let (low, high) = image.bounds();
            let larger = self.state.crop.union(Area::around(low, high));
            if can_be_saved(larger, self.state.frame) {
                self.state.crop = larger;
            }
        }
    }

    /// Where items can be seen, before cropping.
    pub fn canvas(&self) -> Area {
        self.base.area().union(self.state.crop)
    }

    /// Takes back cropping, rotating and flipping.
    pub fn reset(&mut self) {
        self.begin();
        for turn in self.state.turned.steps_back() {
            self.turn(turn);
        }
        self.state.crop = self.whole(&self.state);
        self.commit();
    }

    /// Whether `reset` would change anything.
    pub fn is_cropped_or_turned(&self) -> bool {
        self.state.turned != Orientation::default() || self.state.crop != self.whole(&self.state)
    }

    /// Drops a change that was not committed.
    pub fn cancel(&mut self) {
        if let Some(before) = self.before.take() {
            self.state = before;
            self.refresh_base();
        }
    }

    fn change(&mut self, f: impl FnOnce(&mut State)) {
        let alone = self.before.is_none();
        self.begin();
        f(&mut self.state);
        if alone {
            self.commit();
        }
    }

    /// Adds an item as it usually looks.
    pub fn add(&mut self, shape: Shape, color: Color, size: f32) -> ItemId {
        let mut style = Style::default();
        if matches!(shape, Shape::Highlighter { .. }) {
            style.opacity = HIGHLIGHT;
        }
        self.add_styled(shape, color, size, style)
    }

    pub fn add_styled(&mut self, shape: Shape, color: Color, size: f32, style: Style) -> ItemId {
        let id = self.next_id;
        self.next_id += 1;
        let item = Arc::new(Item {
            id,
            shape,
            color,
            size,
            style,
        });
        self.change(|state| state.items.push(item));
        id
    }

    pub fn update(&mut self, id: ItemId, f: impl FnOnce(&mut Item)) {
        self.change(|state| {
            if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
                f(Arc::make_mut(item));
            }
        });
    }

    /// Adds a point to a pen or highlighter line.
    pub fn extend_line(&mut self, id: ItemId, at: Point) {
        self.update(id, |item| {
            if let Some(points) = item.points_mut()
                && points.last() != Some(&at)
            {
                points.push(at);
            }
        });
    }

    pub fn delete(&mut self, id: ItemId) {
        self.change(|state| state.items.retain(|item| item.id != id));
    }

    pub fn duplicate(&mut self, id: ItemId) -> Option<ItemId> {
        const SHIFT: f32 = 12.0;
        let next = self.next_number();
        let mut copy = Item::clone(self.item(id)?);
        if let Shape::Marker { number, .. } = &mut copy.shape {
            *number = next;
        }
        copy.move_by(SHIFT, SHIFT);
        Some(self.add_styled(copy.shape, copy.color, copy.size, copy.style))
    }

    /// The number for the next marker: one more than the newest marker has.
    pub fn next_number(&self) -> u32 {
        let markers = self.state.items.iter().filter_map(|item| match item.shape {
            Shape::Marker { number, .. } => Some((item.id, number)),
            _ => None,
        });
        markers
            .max()
            .map_or(1, |(_, number)| number.saturating_add(1).min(MAX_NUMBER))
    }

    /// Puts a background around the picture. Does nothing if that would be too large to save.
    pub fn set_frame(&mut self, frame: Option<Frame>) -> bool {
        let fits = frame.is_none_or(|frame| frame.fits(self.state.crop));
        if fits {
            self.change(|state| state.frame = frame);
        }
        fits
    }

    pub fn reorder(&mut self, id: ItemId, order: Order) {
        self.change(|state| {
            let Some(at) = state.items.iter().position(|item| item.id == id) else {
                return;
            };
            match order {
                Order::Forward if at + 1 < state.items.len() => state.items.swap(at, at + 1),
                Order::Backward if at > 0 => state.items.swap(at, at - 1),
                _ => {}
            }
        });
    }

    /// Cuts the picture to `area`. Where it reaches past the edge, there is clear space, or what
    /// was cut away before. An area that is not next to the visible part does nothing.
    pub fn crop(&mut self, area: Area) {
        let area = area.intersect(self.crop_limit());
        if area.touches(self.state.crop) && can_be_saved(area, self.state.frame) {
            self.change(|state| state.crop = area);
        }
    }

    /// How far a crop can reach: on each side as much again as there is.
    pub fn crop_limit(&self) -> Area {
        let (width, height) = self.state.crop.size();
        self.state.crop.grow(width.max(height) as i32)
    }

    pub fn turn(&mut self, turn: Turn) {
        let (width, height) = self.base.size();
        let size = (width as f32, height as f32);
        self.change(|state| {
            for item in &mut state.items {
                Arc::make_mut(item).turn(turn, size);
            }
            let (a, b) = state.crop.corners();
            state.crop = Area::around(turn.apply(a, size), turn.apply(b, size));
            state.turned = state.turned.then(turn);
        });
        self.refresh_base();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(state) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.state, state));
            self.refresh_base();
        }
    }

    pub fn redo(&mut self) {
        self.commit();
        if let Some(state) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.state, state));
            self.refresh_base();
        }
    }

    /// Remembers what was saved, which may be older than what is there by now.
    pub fn mark_saved(&mut self, saved: State) {
        self.saved = saved;
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.state != self.saved
    }

    fn refresh_base(&mut self) {
        let turned = self.state.turned;
        if turned == self.base_turned {
            return;
        }
        self.base = if turned == Orientation::default() {
            self.source.clone()
        } else {
            let (width, height) = turned.size(self.source.size());
            let pixels = turned.apply(self.source.rgba(), self.source.size());
            Arc::new(Picture::new(width, height, pixels).expect("turning keeps the size valid"))
        };
        self.base_turned = turned;
    }
}
