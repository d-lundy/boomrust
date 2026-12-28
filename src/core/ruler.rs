//! The screen ruler: how far it is from a pixel to where the color changes, and how a size is written.

use super::{picture::Picture, selection::PixelRect};

/// Colors that differ by less than this, all channels together, are the same area. Shadows and pictures
/// with a little noise should not end a line at once.
const EDGE: u32 = 24;

/// The room around a pixel: left, right, up and down until the color changes. `part` reads a part of the
/// picture, which has `pixels`. Only one row and one column are read.
pub fn room_at(
    (x, y): (u32, u32),
    pixels: (u32, u32),
    part: impl Fn(PixelRect) -> Option<Picture>,
) -> Option<PixelRect> {
    if x >= pixels.0 || y >= pixels.1 {
        return None;
    }
    let row = part(PixelRect {
        x: 0,
        y,
        width: pixels.0,
        height: 1,
    })?;
    let column = part(PixelRect {
        x,
        y: 0,
        width: 1,
        height: pixels.1,
    })?;
    let (left, right) = same_color(row.rgba(), x as usize)?;
    let (top, bottom) = same_color(column.rgba(), y as usize)?;
    Some(PixelRect {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

/// The first pixel of a line that looks like the one at `at`, and the one after the last.
fn same_color(line: &[u8], at: usize) -> Option<(usize, usize)> {
    let line = line.as_chunks::<4>().0;
    let color = line.get(at)?;
    let is_other = |other: &[u8; 4]| {
        let by = |n: usize| u32::from(color[n].abs_diff(other[n]));
        by(0) + by(1) + by(2) >= EDGE
    };
    let left = line[..at].iter().rposition(is_other).map_or(0, |n| n + 1);
    let right = line[at..].iter().position(is_other);
    Some((left, right.map_or(line.len(), |n| at + n)))
}

/// What to draw for `room`: a line across and one down through the pixel, and a short one at each end.
/// `scale` is how many pixels a point has.
pub fn lines(
    room: PixelRect,
    (x, y): (u32, u32),
    scale: f64,
    pixels: (u32, u32),
) -> [PixelRect; 6] {
    /// In points.
    const END: f64 = 9.0;
    let thick = (scale.round() as u32).max(1);
    let long = (END * scale).round() as u32;
    let (right, bottom) = (room.x + room.width, room.y + room.height);
    let clipped = |x: u32, y: u32, width: u32, height: u32| PixelRect {
        x,
        y,
        width: width.min(pixels.0.saturating_sub(x)),
        height: height.min(pixels.1.saturating_sub(y)),
    };
    let start = |at: u32, size: u32| at.saturating_sub(size / 2);
    let across = |y| clipped(start(x, long), y, long, thick);
    let down = |x| clipped(x, start(y, long), thick, long);
    [
        clipped(room.x, start(y, thick), room.width, thick),
        clipped(start(x, thick), room.y, thick, room.height),
        down(room.x),
        down(right.saturating_sub(thick)),
        across(room.y),
        across(bottom.saturating_sub(thick)),
    ]
}

/// A size as it is shown and copied. `scale` is 1 for pixels, or how many of them count as one.
pub fn size_text(area: PixelRect, scale: f64) -> String {
    let one = |pixels: u32| {
        let tenths = (f64::from(pixels) / scale * 10.0).round();
        if tenths % 10.0 == 0.0 {
            format!("{:.0}", tenths / 10.0)
        } else {
            format!("{:.1}", tenths / 10.0)
        }
    };
    format!("{} × {}", one(area.width), one(area.height))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// A picture whose pixels are gray.
    fn picture(width: u32, height: u32, gray: impl Fn(u32, u32) -> u8) -> Picture {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let gray = gray(x, y);
                rgba.extend([gray, gray, gray, 255]);
            }
        }
        Picture::new(width, height, rgba).unwrap()
    }

    fn room(picture: &Picture, at: (u32, u32)) -> Option<PixelRect> {
        room_at(at, picture.size(), |area| part(picture, area))
    }

    fn part(picture: &Picture, area: PixelRect) -> Option<Picture> {
        let mut rgba = Vec::new();
        for y in area.y..area.y + area.height {
            let start = (y * picture.size().0 + area.x) as usize * 4;
            rgba.extend(&picture.rgba()[start..start + area.width as usize * 4]);
        }
        Picture::new(area.width, area.height, rgba).ok()
    }

    #[test]
    fn a_line_ends_where_the_color_changes() {
        // A white box in a gray picture.
        let inside = |x, y| (10..30).contains(&x) && (5..12).contains(&y);
        let all = picture(50, 40, |x, y| if inside(x, y) { 255 } else { 100 });
        let found = PixelRect {
            x: 10,
            y: 5,
            width: 20,
            height: 7,
        };
        for at in [(10, 5), (29, 11), (15, 8)] {
            assert_eq!(room(&all, at), Some(found));
        }
        // Left of the box, the way to the right ends at it.
        let beside = room(&all, (4, 8)).unwrap();
        assert_eq!((beside.x, beside.width), (0, 10));
        assert_eq!((beside.y, beside.height), (0, 40));
        assert_eq!(room(&all, (50, 0)), None);
        assert_eq!(room(&all, (0, 40)), None);
        assert_eq!(room_at((0, 0), (5, 5), |_| None), None);
    }

    #[test]
    fn a_little_noise_is_no_edge() {
        let all = picture(40, 3, |x, _| 200 + (x % 3) as u8);
        assert_eq!(room(&all, (20, 1)), Some(PixelRect::whole((40, 3))));
    }

    #[test]
    fn a_size_can_count_points() {
        let area = PixelRect {
            x: 0,
            y: 0,
            width: 300,
            height: 101,
        };
        assert_eq!(size_text(area, 1.0), area.label());
        assert_eq!(size_text(area, 2.0), "150 × 50.5");
        assert_eq!(size_text(area, 1.5), "200 × 67.3");
    }

    proptest! {
        #[test]
        fn the_room_has_only_one_color_on_both_lines(
            grays in prop::collection::vec(prop::sample::select(vec![0u8, 60, 255]), 12 * 9),
            x in 0u32..12,
            y in 0u32..9,
            scale in 0.5f64..4.0,
        ) {
            let gray = |x: u32, y: u32| grays[(y * 12 + x) as usize];
            let all = picture(12, 9, gray);
            let room = room(&all, (x, y)).unwrap();
            prop_assert!(room.has((x, y)) && room.is_inside((12, 9)));
            let (right, bottom) = (room.x + room.width, room.y + room.height);
            prop_assert!((room.x..right).all(|n| gray(n, y) == gray(x, y)));
            prop_assert!((room.y..bottom).all(|n| gray(x, n) == gray(x, y)));
            // It could not be larger.
            prop_assert!(room.x == 0 || gray(room.x - 1, y) != gray(x, y));
            prop_assert!(right == 12 || gray(right, y) != gray(x, y));
            prop_assert!(room.y == 0 || gray(x, room.y - 1) != gray(x, y));
            prop_assert!(bottom == 9 || gray(x, bottom) != gray(x, y));
            for line in lines(room, (x, y), scale, (12, 9)) {
                prop_assert!(line.is_inside((12, 9)) && line.width > 0 && line.height > 0);
            }
        }
    }
}
