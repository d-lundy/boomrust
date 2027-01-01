//! What a capture gives, whoever took it.

use super::canvas::Canvas;
use crate::core::{
    card::Near,
    picture::Picture,
    selection::{PixelRect, PointRect},
};

/// A display, in the units of the desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// A name that stays the same after a restart.
    pub name: String,
    pub area: PointRect,
    /// How much larger than usual everything should be, in pixels of the picture.
    pub scale: f64,
}

/// A frozen picture of one display.
pub struct Shot {
    pub display: Display,
    pub picture: Canvas,
    /// Where the windows are, from front to back, in pixels of the picture. Wayland does not tell.
    pub windows: Vec<PointRect>,
}

impl Shot {
    pub fn pixels(&self) -> (u32, u32) {
        self.picture.size()
    }

    pub fn part(&self, area: PixelRect) -> Result<Picture, String> {
        self.picture.part(area)
    }

    /// Where an area of the picture is on the desktop.
    pub fn place_of(&self, area: PixelRect) -> PointRect {
        let display = self.display.area;
        let across = display.width / f64::from(self.picture.width);
        let down = display.height / f64::from(self.picture.height);
        PointRect {
            x: display.x + f64::from(area.x) * across,
            y: display.y + f64::from(area.y) * down,
            width: f64::from(area.width) * across,
            height: f64::from(area.height) * down,
        }
    }

    /// The same for a window of another process. Those have numbers of their own for the displays.
    pub fn near(&self, area: PixelRect) -> Near {
        Near {
            display: 0,
            screen: self.display.area,
            area: self.place_of(area),
        }
    }
}

/// Cuts the display out of a picture that shows all of them.
pub fn cut_out(all: &Canvas, desktop: PointRect, display: &Display) -> Result<Canvas, String> {
    let across = f64::from(all.width) / desktop.width.max(1.0);
    let down = f64::from(all.height) / desktop.height.max(1.0);
    let place = PointRect {
        x: (display.area.x - desktop.x) * across,
        y: (display.area.y - desktop.y) * down,
        width: display.area.width * across,
        height: display.area.height * down,
    };
    // Whole pixels, because a display has no half ones.
    let whole = |value: f64| value.round().max(0.0) as i32;
    let left = whole(place.x).min(all.width);
    let top = whole(place.y).min(all.height);
    let right = whole(place.x + place.width).min(all.width);
    let bottom = whole(place.y + place.height).min(all.height);
    let mut part = Canvas::new((right - left).max(0) as u32, (bottom - top).max(0) as u32)?;
    let width = part.width as usize;
    for (to, y) in part.pixels.chunks_exact_mut(width).zip(top..) {
        to.copy_from_slice(&all.row(y)[left as usize..right as usize]);
    }
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_display_gets_its_own_part() {
        let mut all = Canvas::new(300, 100).unwrap();
        for (n, pixel) in all.pixels.iter_mut().enumerate() {
            *pixel = n as u32;
        }
        let place = |x, width| PointRect {
            x,
            y: 0.0,
            width,
            height: 50.0,
        };
        let desktop = PointRect {
            x: -50.0,
            ..place(0.0, 150.0)
        };
        let display = |area| Display {
            name: "one".into(),
            area,
            scale: 2.0,
        };
        let left = cut_out(&all, desktop, &display(place(-50.0, 50.0))).unwrap();
        let right = cut_out(&all, desktop, &display(place(0.0, 100.0))).unwrap();
        assert_eq!((left.size(), right.size()), ((100, 100), (200, 100)));
        assert_eq!(left.row(1)[0], 300);
        assert_eq!(right.row(1)[0], 400);
        assert_eq!(right.row(99)[199], 29_999);
        assert!(cut_out(&all, desktop, &display(place(500.0, 50.0))).is_err());

        let shot = Shot {
            display: display(place(-50.0, 50.0)),
            picture: left,
            windows: Vec::new(),
        };
        let area = PixelRect {
            x: 20,
            y: 10,
            width: 40,
            height: 30,
        };
        let place = shot.place_of(area);
        assert_eq!((place.x, place.y), (-40.0, 5.0));
        assert_eq!((place.width, place.height), (20.0, 15.0));
    }
}
