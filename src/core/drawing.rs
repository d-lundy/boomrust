//! What is drawn over the screen. The window only shows it.

use std::{f32::consts::FRAC_PI_4, sync::Arc};

use super::{
    document::Color,
    geometry::{Point, point},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Pen,
    Arrow,
    Line,
    Box,
    Number,
}

impl Tool {
    pub const ALL: [Self; 5] = [Self::Pen, Self::Arrow, Self::Line, Self::Box, Self::Number];
}

/// From thin to thick, in points.
pub const WIDTHS: [f32; 3] = [3.0, 6.0, 12.0];

pub const COLORS: [(&str, Color); 6] = [
    ("Red", [255, 59, 48]),
    ("Yellow", [255, 204, 0]),
    ("Green", [52, 199, 89]),
    ("Blue", [0, 122, 255]),
    ("White", [255, 255, 255]),
    ("Black", [0, 0, 0]),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Pen(Vec<Point>),
    Arrow(Point, Point),
    Line(Point, Point),
    Box(Point, Point),
    Number(Point, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Each display has a window of its own, and a mark is on one of them.
    pub display: usize,
    pub shape: Shape,
    pub color: Color,
    pub width: f32,
}

impl Mark {
    /// How far the middle of a number is from its edge.
    pub fn radius(&self) -> f32 {
        10.0 + self.width * 1.5
    }

    /// Where the shaft of an arrow ends, and the three corners of its tip.
    pub fn tip(&self) -> Option<(Point, [Point; 3])> {
        let Shape::Arrow(from, to) = self.shape else {
            return None;
        };
        let (x, y) = (to.x - from.x, to.y - from.y);
        let length = x.hypot(y);
        if length == 0.0 {
            return None;
        }
        let (x, y) = (x / length, y / length);
        // A short arrow is only a tip.
        let long = (self.width * 3.0 + 6.0).min(length);
        let wide = long * 0.55;
        let foot = point(to.x - x * long, to.y - y * long);
        let corners = [
            to,
            point(foot.x - y * wide, foot.y + x * wide),
            point(foot.x + y * wide, foot.y - x * wide),
        ];
        // The shaft reaches a little into the tip, so that there is no gap.
        let end = point(foot.x + x * long * 0.2, foot.y + y * long * 0.2);
        Some((end, corners))
    }
}

/// Points of a pen that are closer than this look the same, and only cost time.
const STEP: f32 = 1.5;
/// A line that goes less far was a click.
const LEAST: f32 = 4.0;

enum Step {
    Added,
    Cleared(Vec<Arc<Mark>>),
}

#[derive(Default)]
pub struct Drawing {
    marks: Vec<Arc<Mark>>,
    /// The one that is being drawn.
    open: Option<(Mark, Point)>,
    steps: Vec<Step>,
}

impl Drawing {
    pub fn marks(&self) -> &[Arc<Mark>] {
        &self.marks
    }

    pub fn open(&self) -> Option<&Mark> {
        self.open.as_ref().map(|(mark, _)| mark)
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.open.is_none()
    }

    pub fn can_undo(&self) -> bool {
        self.open.is_some() || !self.steps.is_empty()
    }

    pub fn start(&mut self, display: usize, tool: Tool, at: Point, color: Color, width: f32) {
        self.finish();
        let shape = match tool {
            Tool::Pen => Shape::Pen(vec![at]),
            Tool::Arrow => Shape::Arrow(at, at),
            Tool::Line => Shape::Line(at, at),
            Tool::Box => Shape::Box(at, at),
            Tool::Number => Shape::Number(at, self.next_number()),
        };
        let mark = Mark {
            display,
            shape,
            color,
            width,
        };
        self.open = Some((mark, at));
    }

    /// Goes on to this point. With `is_straight`, lines have one of eight directions, and boxes are
    /// square.
    pub fn go_to(&mut self, at: Point, is_straight: bool) {
        let Some((mark, start)) = &mut self.open else {
            return;
        };
        match &mut mark.shape {
            Shape::Pen(points) => {
                if points.last().is_none_or(|last| distance(*last, at) >= STEP) {
                    points.push(at);
                }
            }
            Shape::Arrow(_, to) | Shape::Line(_, to) => *to = straight(*start, at, is_straight),
            Shape::Box(_, to) => *to = square(*start, at, is_straight),
            Shape::Number(place, _) => *place = at,
        }
    }

    /// Keeps what is being drawn, unless it is only a click where a line needs two ends.
    pub fn finish(&mut self) {
        let Some((mark, _)) = self.open.take() else {
            return;
        };
        let is_there = match mark.shape {
            Shape::Pen(_) | Shape::Number(..) => true,
            Shape::Arrow(from, to) | Shape::Line(from, to) | Shape::Box(from, to) => {
                distance(from, to) >= LEAST
            }
        };
        if is_there {
            self.marks.push(Arc::new(mark));
            self.steps.push(Step::Added);
        }
    }

    pub fn undo(&mut self) {
        if self.open.take().is_some() {
            return;
        }
        match self.steps.pop() {
            Some(Step::Added) => drop(self.marks.pop()),
            Some(Step::Cleared(marks)) => self.marks = marks,
            None => {}
        }
    }

    /// Takes everything away. `undo` brings it back.
    pub fn clear(&mut self) {
        self.finish();
        if !self.marks.is_empty() {
            self.steps
                .push(Step::Cleared(std::mem::take(&mut self.marks)));
        }
    }

    /// One more than the newest number on the screen.
    fn next_number(&self) -> u32 {
        let newest = self.marks.iter().rev().find_map(|mark| match mark.shape {
            Shape::Number(_, number) => Some(number),
            _ => None,
        });
        newest.map_or(1, |number| number.saturating_add(1))
    }
}

fn distance(a: Point, b: Point) -> f32 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn straight(start: Point, at: Point, is_wanted: bool) -> Point {
    if !is_wanted {
        return at;
    }
    let (x, y) = (at.x - start.x, at.y - start.y);
    let (sin, cos) = ((y.atan2(x) / FRAC_PI_4).round() * FRAC_PI_4).sin_cos();
    let length = x * cos + y * sin;
    point(start.x + length * cos, start.y + length * sin)
}

fn square(start: Point, at: Point, is_wanted: bool) -> Point {
    if !is_wanted {
        return at;
    }
    let (x, y) = (at.x - start.x, at.y - start.y);
    let side = x.abs().max(y.abs());
    point(start.x + side.copysign(x), start.y + side.copysign(y))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const RED: Color = [255, 0, 0];

    fn draw(drawing: &mut Drawing, tool: Tool, from: Point, to: Point) {
        drawing.start(0, tool, from, RED, 6.0);
        drawing.go_to(to, false);
        drawing.finish();
    }

    fn shapes(drawing: &Drawing) -> Vec<Shape> {
        drawing.marks().iter().map(|m| m.shape.clone()).collect()
    }

    #[test]
    fn a_click_draws_only_what_needs_no_second_end() {
        let mut drawing = Drawing::default();
        let at = point(5.0, 5.0);
        for tool in Tool::ALL {
            draw(&mut drawing, tool, at, point(6.0, 6.0));
        }
        assert_eq!(
            shapes(&drawing),
            [Shape::Pen(vec![at]), Shape::Number(point(6.0, 6.0), 1),]
        );
    }

    #[test]
    fn undo_goes_back_one_by_one_and_brings_back_what_was_cleared() {
        let mut drawing = Drawing::default();
        let (a, b) = (point(0.0, 0.0), point(50.0, 20.0));
        assert!(!drawing.can_undo());
        draw(&mut drawing, Tool::Number, a, a);
        draw(&mut drawing, Tool::Number, b, b);
        drawing.clear();
        // Nothing is left to clear, so this is no step.
        drawing.clear();
        assert!(drawing.is_empty());
        draw(&mut drawing, Tool::Number, b, b);
        assert_eq!(shapes(&drawing), [Shape::Number(b, 1)]);
        drawing.undo();
        assert!(drawing.is_empty());
        drawing.undo();
        assert_eq!(shapes(&drawing), [Shape::Number(a, 1), Shape::Number(b, 2)]);
        drawing.undo();
        // The number is free again.
        draw(&mut drawing, Tool::Number, b, b);
        assert_eq!(shapes(&drawing), [Shape::Number(a, 1), Shape::Number(b, 2)]);
        drawing.start(0, Tool::Line, a, RED, 3.0);
        drawing.undo();
        assert_eq!(drawing.marks().len(), 2);
        for _ in 0..3 {
            drawing.undo();
        }
        assert!(drawing.is_empty() && !drawing.can_undo());
    }

    #[test]
    fn shift_makes_lines_straight_and_boxes_square() {
        let mut drawing = Drawing::default();
        drawing.start(1, Tool::Line, point(10.0, 10.0), RED, 3.0);
        drawing.go_to(point(110.0, 14.0), true);
        let Some(Shape::Line(_, to)) = drawing.open().map(|mark| mark.shape.clone()) else {
            panic!("it is a line");
        };
        assert!((to.y - 10.0).abs() < 0.01 && (to.x - 110.0).abs() < 0.1);
        drawing.start(1, Tool::Box, point(10.0, 10.0), RED, 3.0);
        drawing.go_to(point(-20.0, 15.0), true);
        drawing.finish();
        assert_eq!(
            shapes(&drawing)[1],
            Shape::Box(point(10.0, 10.0), point(-20.0, 40.0))
        );
    }

    #[test]
    fn a_pen_that_stands_still_adds_nothing() {
        let mut drawing = Drawing::default();
        drawing.start(0, Tool::Pen, point(0.0, 0.0), RED, 3.0);
        for step in 0..1000 {
            drawing.go_to(point(step as f32 * 0.01, 0.0), false);
        }
        drawing.finish();
        let Shape::Pen(points) = &drawing.marks()[0].shape else {
            panic!("it is a pen");
        };
        assert!(points.len() < 10);
    }

    proptest! {
        #[test]
        fn nothing_breaks(
            steps in proptest::collection::vec(
                (0_u8..9, -1e4_f32..1e4, -1e4_f32..1e4, any::<bool>()),
                0..60,
            ),
        ) {
            let mut drawing = Drawing::default();
            let mut kept = 0;
            for (what, x, y, is_straight) in steps {
                match what {
                    0..=4 => drawing.start(0, Tool::ALL[usize::from(what)], point(x, y), RED, 6.0),
                    5 => drawing.go_to(point(x, y), is_straight),
                    6 => drawing.finish(),
                    7 => drawing.undo(),
                    _ => drawing.clear(),
                }
                for mark in drawing.marks().iter().map(|mark| &**mark).chain(drawing.open()) {
                    if let Some((end, corners)) = mark.tip() {
                        for at in corners.into_iter().chain([end]) {
                            prop_assert!(at.x.is_finite() && at.y.is_finite());
                        }
                    }
                }
                kept += 1;
            }
            // Everything can be undone.
            for _ in 0..=kept * 2 {
                drawing.undo();
            }
            prop_assert!(drawing.is_empty() && !drawing.can_undo());
        }
    }
}
