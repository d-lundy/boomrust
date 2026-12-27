//! Which part of the picture the editor shows, and how large.
//!
//! The canvas is measured in device pixels, so at 100% one pixel of the picture is one
//! pixel of the screen.

use super::geometry::{Area, Point, point};

pub const LARGEST: f32 = 32.0;
const SMALLEST: f32 = 0.05;
/// Empty space around a picture that is fitted to the window.
const MARGIN: f32 = 24.0;

fn margin(canvas: f32) -> f32 {
    MARGIN.min(canvas / 8.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// `None` fits the picture to the window.
    zoom: Option<f32>,
    /// The point of the picture in the middle of the canvas.
    center: Point,
    canvas: (f32, f32),
    /// Space at the top and the bottom of the canvas that controls cover. A picture is fitted
    /// between them, and a larger one goes under them.
    covered: (f32, f32),
    /// The visible part of the picture.
    picture: Area,
}

impl View {
    pub fn new(picture: Area) -> Self {
        let mut view = Self {
            zoom: None,
            center: Point::default(),
            canvas: (64.0, 64.0),
            covered: (0.0, 0.0),
            picture,
        };
        view.settle();
        view
    }

    pub fn set_canvas(&mut self, width: f32, height: f32) {
        // A window can be tiny for a moment while it opens.
        self.canvas = (width.max(64.0), height.max(64.0));
        self.settle();
    }

    pub fn set_covered(&mut self, top: f32, bottom: f32) {
        self.covered = (top, bottom);
        self.settle();
    }

    /// In a window that is too small, controls are ignored.
    fn covered(&self) -> (f32, f32) {
        let (top, bottom) = self.covered;
        if self.canvas.1 - top - bottom >= 64.0 {
            (top, bottom)
        } else {
            (0.0, 0.0)
        }
    }

    /// The height between the controls.
    fn free_height(&self) -> f32 {
        let (top, bottom) = self.covered();
        self.canvas.1 - top - bottom
    }

    pub fn canvas(&self) -> (f32, f32) {
        self.canvas
    }

    pub fn set_picture(&mut self, picture: Area) {
        if self.picture != picture {
            self.picture = picture;
            self.settle();
        }
    }

    pub fn is_fitted(&self) -> bool {
        self.zoom.is_none()
    }

    /// Device pixels per pixel of the picture. Fitting never enlarges a small picture.
    pub fn scale(&self) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let fit =
                |canvas: f32, picture: u32| (canvas - 2.0 * margin(canvas)) / picture.max(1) as f32;
            fit(self.canvas.0, self.picture.width())
                .min(fit(self.free_height(), self.picture.height()))
                .clamp(0.001, 1.0)
        })
    }

    /// Where the top left corner of the whole picture is. Whole numbers, so that pixels
    /// stay sharp at 100%.
    fn origin(&self) -> Point {
        let scale = self.scale();
        point(
            (self.middle().x - self.center.x * scale).round(),
            (self.middle().y - self.center.y * scale).round(),
        )
    }

    pub fn to_canvas(&self, at: Point) -> Point {
        let (origin, scale) = (self.origin(), self.scale());
        point(origin.x + at.x * scale, origin.y + at.y * scale)
    }

    pub fn to_picture(&self, at: Point) -> Point {
        let (origin, scale) = (self.origin(), self.scale());
        point((at.x - origin.x) / scale, (at.y - origin.y) / scale)
    }

    /// The part of the picture that is on the canvas.
    pub fn on_canvas(&self) -> Area {
        let (width, height) = self.canvas;
        Area::around(
            self.to_picture(Point::default()),
            self.to_picture(point(width, height)),
        )
        .intersect(self.picture)
    }

    pub fn fit(&mut self) {
        self.zoom = None;
        self.settle();
    }

    /// Sets the zoom and keeps the point under `at` where it is.
    pub fn zoom_to(&mut self, zoom: f32, at: Point) {
        let zoom = if zoom.is_finite() { zoom } else { 1.0 };
        let before = self.to_picture(at);
        let smallest = SMALLEST.min(
            Self {
                zoom: None,
                ..*self
            }
            .scale(),
        );
        let zoom = zoom.clamp(smallest, LARGEST);
        self.zoom = Some(zoom);
        self.center = point(
            before.x + (self.middle().x - at.x) / zoom,
            before.y + (self.middle().y - at.y) / zoom,
        );
        self.settle();
    }

    pub fn zoom_by(&mut self, factor: f32, at: Point) {
        self.zoom_to(self.scale() * factor, at);
    }

    /// The next step up or down from a list of round numbers.
    pub fn step(&mut self, larger: bool) {
        const STEPS: [f32; 14] = [
            0.05, 0.1, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 8.0, 12.0, 16.0, 32.0,
        ];
        let now = self.scale();
        let next = if larger {
            STEPS.iter().find(|step| **step > now * 1.001)
        } else {
            STEPS.iter().rev().find(|step| **step < now * 0.999)
        };
        if let Some(next) = next {
            self.zoom_to(*next, self.middle());
        }
    }

    pub fn middle(&self) -> Point {
        point(
            self.canvas.0 / 2.0,
            self.covered().0 + self.free_height() / 2.0,
        )
    }

    /// Moves the picture by device pixels.
    pub fn pan_by(&mut self, x: f32, y: f32) {
        let scale = self.scale();
        self.center = point(self.center.x - x / scale, self.center.y - y / scale);
        self.settle();
    }

    /// Centers a picture that fits, and keeps a larger one from leaving the window.
    fn settle(&mut self) {
        let scale = self.scale();
        let axis = |center: f32, canvas: f32, low: i32, high: i32| {
            let (low, high) = (low as f32, high as f32);
            let half = (canvas / 2.0 - margin(canvas)) / scale;
            if high - low <= half * 2.0 || !center.is_finite() {
                f32::midpoint(low, high)
            } else {
                center.clamp(low + half, high - half)
            }
        };
        self.center = point(
            axis(
                self.center.x,
                self.canvas.0,
                self.picture.left,
                self.picture.right,
            ),
            axis(
                self.center.y,
                self.free_height(),
                self.picture.top,
                self.picture.bottom,
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[derive(Clone, Debug)]
    enum Step {
        Zoom(f32, f32, f32),
        Next(bool),
        Pan(f32, f32),
        Fit,
        Canvas(f32, f32),
        Covered(f32, f32),
        Picture(i32, i32, i32, i32),
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let step = prop_oneof![
            (any::<f32>(), 0f32..2000.0, 0f32..2000.0).prop_map(|(f, x, y)| Step::Zoom(f, x, y)),
            any::<bool>().prop_map(Step::Next),
            (any::<f32>(), any::<f32>()).prop_map(|(x, y)| Step::Pan(x, y)),
            Just(Step::Fit),
            (0f32..4000.0, 0f32..4000.0).prop_map(|(w, h)| Step::Canvas(w, h)),
            (0f32..200.0, 0f32..200.0).prop_map(|(a, b)| Step::Covered(a, b)),
            (0i32..4000, 0i32..4000, 1i32..4000, 1i32..4000)
                .prop_map(|(x, y, w, h)| Step::Picture(x, y, x + w, y + h)),
        ];
        prop::collection::vec(step, 0..20)
    }

    proptest! {
        #[test]
        fn the_picture_never_gets_lost(steps in steps()) {
            let mut view = View::new(Area::of_size(800, 600));
            view.set_canvas(1000.0, 700.0);
            for step in steps {
                match step {
                    Step::Zoom(factor, x, y) => view.zoom_by(factor, point(x, y)),
                    Step::Next(larger) => view.step(larger),
                    Step::Pan(x, y) => view.pan_by(x, y),
                    Step::Fit => view.fit(),
                    Step::Canvas(width, height) => view.set_canvas(width, height),
                    Step::Covered(top, bottom) => view.set_covered(top, bottom),
                    Step::Picture(a, b, c, d) => view.set_picture(Area::new(a, b, c, d)),
                }
                prop_assert!(view.scale().is_finite() && view.scale() > 0.0);
                prop_assert!(!view.on_canvas().is_empty());
                let at = point(view.picture.left as f32, view.picture.top as f32);
                let back = view.to_picture(view.to_canvas(at));
                let slack = 0.01 + 0.1 / view.scale();
                prop_assert!((back.x - at.x).abs() < slack && (back.y - at.y).abs() < slack);
            }
        }
    }

    #[test]
    fn fitting_shrinks_but_never_enlarges() {
        let mut view = View::new(Area::of_size(100, 100));
        view.set_canvas(1000.0, 1000.0);
        assert!((view.scale() - 1.0).abs() < f32::EPSILON);
        view.set_picture(Area::of_size(2000, 1000));
        assert!((view.scale() - 952.0 / 2000.0).abs() < 0.001);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut view = View::new(Area::of_size(4000, 4000));
        view.set_canvas(1000.0, 1000.0);
        view.zoom_to(1.0, view.middle());
        let at = point(300.0, 700.0);
        let before = view.to_picture(at);
        view.zoom_by(3.0, at);
        let after = view.to_picture(at);
        assert!((before.x - after.x).abs() < 1.0 && (before.y - after.y).abs() < 1.0);
    }
}
