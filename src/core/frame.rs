//! A background around the picture, with rounded corners and a shadow.
//!
//! It is one layer on top of the picture, with a hole where the picture shows. The window and
//! the exported file use the same layer.

use super::{
    document::Color,
    geometry::Area,
    picture::byte_size,
    render::{over, with_alpha, without_alpha},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    /// Clear, with only the shadow.
    Clear,
    Plain(Color),
    Gradient {
        from: Color,
        to: Color,
        /// In degrees: 0 goes up, 90 to the right.
        angle: u16,
    },
}

const fn slanted(from: Color, to: Color) -> Background {
    Background::Gradient {
        from,
        to,
        angle: 135,
    }
}

pub const BACKGROUNDS: [(&str, Background); 8] = [
    ("Ocean", slanted([56, 132, 255], [98, 220, 233])),
    ("Dusk", slanted([94, 72, 232], [240, 110, 170])),
    ("Ember", slanted([255, 94, 98], [255, 183, 94])),
    ("Meadow", slanted([22, 160, 133], [168, 224, 99])),
    ("Mist", slanted([214, 224, 240], [246, 240, 250])),
    ("Night", slanted([28, 32, 52], [72, 84, 120])),
    ("Paper", Background::Plain([255, 255, 255])),
    ("Ink", Background::Plain([22, 22, 24])),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    Small,
    Medium,
    Large,
}

impl Padding {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub background: Background,
    pub padding: Padding,
    pub is_rounded: bool,
    pub has_shadow: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            background: BACKGROUNDS[0].1,
            padding: Padding::Medium,
            is_rounded: true,
            has_shadow: true,
        }
    }
}

impl Frame {
    /// How much is added on each side of a picture of this size.
    pub fn margin(self, (width, height): (u32, u32)) -> i32 {
        let part = match self.padding {
            Padding::Small => 0.04,
            Padding::Medium => 0.08,
            Padding::Large => 0.14,
        };
        (width.max(height) as f32 * part).round().max(8.0) as i32
    }

    pub fn around(self, picture: Area) -> Area {
        picture.grow(self.margin(picture.size()))
    }

    /// Whether the picture is still small enough to save with this frame.
    pub fn fits(self, picture: Area) -> bool {
        let (width, height) = self.around(picture).size();
        byte_size(width, height).is_ok()
    }

    /// Calls `put` for each pixel, row by row, with the color, how much of the picture shows
    /// there and how much of the shadow. Returns the size.
    fn each(
        self,
        size: (u32, u32),
        scale: f32,
        mut put: impl FnMut(Color, f32, f32),
    ) -> (u32, u32) {
        let (width, height) = (size.0 as f32, size.1 as f32);
        let margin = self.margin(size) as f32;
        let outer = (width + margin * 2.0, height + margin * 2.0);
        let radius = if self.is_rounded {
            (width.min(height) * 0.03).clamp(4.0, 28.0)
        } else {
            0.0
        };
        let (from, to, angle) = match self.background {
            Background::Clear => ([0; 3], [0; 3], 0),
            Background::Plain(color) => (color, color, 0),
            Background::Gradient { from, to, angle } => (from, to, angle % 360),
        };
        // From one corner to the other, as on web pages.
        let (across, up) = f32::from(angle).to_radians().sin_cos();
        let length = (outer.0 * across).abs() + (outer.1 * up).abs();
        let columns = (outer.0 * scale).round().max(1.0) as u32;
        let rows = (outer.1 * scale).round().max(1.0) as u32;
        let (step_x, step_y) = (outer.0 / columns as f32, outer.1 / rows as f32);
        for row in 0..rows {
            let y = (row as f32 + 0.5) * step_y;
            for column in 0..columns {
                let x = (column as f32 + 0.5) * step_x;
                let place = (x - margin, y - margin);
                let outside = distance(place, (width, height), radius);
                let hole = (0.5 - outside / step_x).clamp(0.0, 1.0);
                if hole >= 1.0 {
                    put([0; 3], 1.0, 0.0);
                    continue;
                }
                let shadow = if self.has_shadow {
                    // The light comes from above.
                    let below = (place.0, place.1 - margin * 0.12);
                    let far = distance(below, (width, height), radius).max(0.0);
                    let near = (1.0 - far / (margin * 0.7)).max(0.0);
                    0.34 * near * near
                } else {
                    0.0
                };
                let along =
                    ((x - outer.0 / 2.0) * across - (y - outer.1 / 2.0) * up) / length + 0.5;
                let color = std::array::from_fn(|channel| {
                    let (from, to) = (f32::from(from[channel]), f32::from(to[channel]));
                    (from + (to - from) * along).round() as u8
                });
                put(color, hole, shadow);
            }
        }
        (columns, rows)
    }

    /// The layer for the window, for a picture of this size, `scale` times as large, as RGBA.
    /// A clear background shows `behind`.
    pub fn draw(self, size: (u32, u32), scale: f32, behind: Color) -> (u32, u32, Vec<u8>) {
        let is_clear = self.background == Background::Clear;
        let mut out = Vec::new();
        let (width, height) = self.each(size, scale, |color, hole, shadow| {
            let color = if is_clear { behind } else { color };
            out.extend_from_slice(&layer(color, hole, shadow));
        });
        (width, height, out)
    }

    /// Puts the frame around a picture for the file.
    pub fn wrap(self, size: (u32, u32), picture: &[u8]) -> (u32, u32, Vec<u8>) {
        let margin = self.margin(size) as usize;
        let columns = size.0 as usize + margin * 2;
        let picture = picture.as_chunks::<4>().0;
        let mut out = Vec::with_capacity(columns * (size.1 as usize + margin * 2) * 4);
        let mut at = 0;
        let (width, height) = self.each(size, 1.0, |color, hole, shadow| {
            let (x, y) = (at % columns, at / columns);
            at += 1;
            let is_inside = (margin..margin + size.0 as usize).contains(&x)
                && (margin..margin + size.1 as usize).contains(&y);
            let below = if is_inside {
                with_alpha(picture[(y - margin) * size.0 as usize + x - margin])
            } else {
                [0; 4]
            };
            let pixel = if self.background == Background::Clear {
                let shadow = [0.0, 0.0, 0.0, shadow * 255.0];
                without_alpha(std::array::from_fn(|channel| {
                    let below = f32::from(below[channel]);
                    (below * hole + shadow[channel] * (1.0 - hole)).round() as u8
                }))
            } else {
                // Clear parts are white, like in the window.
                over(
                    with_alpha(layer(color, hole, shadow)),
                    over(below, [255; 4]),
                )
            };
            out.extend_from_slice(&pixel);
        });
        (width, height, out)
    }
}

fn layer(color: Color, hole: f32, shadow: f32) -> [u8; 4] {
    if hole >= 1.0 {
        return [0; 4];
    }
    let [r, g, b] = color.map(|channel| (f32::from(channel) * (1.0 - shadow)).round() as u8);
    [r, g, b, ((1.0 - hole) * 255.0).round() as u8]
}

/// How far a point is from a rounded rectangle at the origin. Below zero inside.
fn distance((x, y): (f32, f32), (width, height): (f32, f32), radius: f32) -> f32 {
    let from_side = |at: f32, side: f32| (at - side / 2.0).abs() - side / 2.0 + radius;
    let (x, y) = (from_side(x, width), from_side(y, height));
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_shows_through_and_the_corners_do_not() {
        for scale in [1.0, 0.5] {
            let frame = Frame::default();
            let (width, height, layer) = frame.draw((200, 100), scale, [0; 3]);
            let margin = frame.margin((200, 100));
            assert_eq!(margin, 16);
            assert_eq!(width, (232.0 * scale) as u32);
            assert_eq!(height, (132.0 * scale) as u32);
            let alpha = |x: f32, y: f32| {
                let (x, y) = ((x * scale) as usize, (y * scale) as usize);
                layer[(y * width as usize + x) * 4 + 3]
            };
            assert_eq!(alpha(116.0, 66.0), 0, "the middle is the picture");
            assert_eq!(alpha(116.0, 18.0), 0);
            assert_eq!(alpha(4.0, 4.0), 255);
            assert!(alpha(16.0, 16.0) > 100, "the corner is round");
        }
    }

    #[test]
    fn a_picture_that_would_get_too_large_is_refused() {
        let frame = Frame::default();
        assert!(frame.fits(Area::of_size(5120, 2880)));
        assert!(!frame.fits(Area::of_size(32_768, 100)));
    }
}
