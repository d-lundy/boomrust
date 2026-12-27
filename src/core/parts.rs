//! Finds the parts of a window, such as a sidebar or a toolbar, from its picture alone.
//!
//! Such parts meet at straight edges that run from one side of the window to the other. So
//! the window is cut at those edges, and then each part again. This needs no permission and
//! works in every app, and a photo or text has no such edges.

use super::{geometry::Area, picture::Picture};

/// Colors that differ by less than this, all channels together, are the same area.
const EDGE: u32 = 8;
/// How much of its length an edge has to be there, in percent. Something may cross it.
const MOST: usize = 85;
/// Looking at this many places along an edge is enough.
const LOOKS: usize = 200;
/// Parts within parts.
const DEPTH: usize = 8;

/// The parts around a pixel, from the largest to the smallest. The whole picture is not one.
/// `least` is how many pixels a part has at least across and down.
pub fn parts_at(picture: &Picture, at: (u32, u32), least: u32) -> Vec<Area> {
    let mut parts = Vec::new();
    let mut area = picture.area();
    let at = (at.0 as i32, at.1 as i32);
    if !(at.0 < area.right && at.1 < area.bottom) {
        return parts;
    }
    for _ in 0..DEPTH {
        let (columns, rows) = edges(picture, area);
        let (left, right) = between(&columns, at.0, (area.left, area.right));
        let (top, bottom) = between(&rows, at.1, (area.top, area.bottom));
        let part = Area::new(left, top, right, bottom);
        // Between the two sides of a dividing line, or in a pattern.
        if part.width() < least || part.height() < least || part == area {
            break;
        }
        // Only the line around a window was cut off.
        let is_border =
            area.width() - part.width() < least && area.height() - part.height() < least;
        if !is_border {
            parts.push(part);
        }
        area = part;
    }
    parts
}

fn between(cuts: &[i32], at: i32, (mut low, mut high): (i32, i32)) -> (i32, i32) {
    for cut in cuts {
        if *cut <= at {
            low = low.max(*cut);
        } else {
            high = high.min(*cut);
        }
    }
    (low, high)
}

/// Where a new area starts, across and down.
fn edges(picture: &Picture, area: Area) -> (Vec<i32>, Vec<i32>) {
    let row_of = |y: i32| {
        let start = (y as usize * picture.size().0 as usize + area.left as usize) * 4;
        picture.rgba()[start..start + area.width() as usize * 4]
            .as_chunks::<4>()
            .0
    };
    let differs = |a: &[u8; 4], b: &[u8; 4]| {
        let by = |n: usize| u32::from(a[n].abs_diff(b[n]));
        by(0) + by(1) + by(2) >= EDGE
    };
    let (width, height) = (area.width() as usize, area.height() as usize);

    let step = height.div_ceil(LOOKS).max(1);
    let mut across = vec![0usize; width];
    let mut looks = 0;
    for y in (area.top..area.bottom).step_by(step) {
        looks += 1;
        for (count, pair) in across[1..].iter_mut().zip(row_of(y).windows(2)) {
            *count += usize::from(differs(&pair[0], &pair[1]));
        }
    }
    let is_edge = |count: usize, looks: usize| count * 100 >= looks * MOST;
    let columns = (area.left..)
        .zip(&across)
        .skip(1)
        .filter(|(_, count)| is_edge(**count, looks))
        .map(|(x, _)| x)
        .collect();

    let step = width.div_ceil(LOOKS).max(1);
    let looks = width.div_ceil(step);
    let rows = (area.top + 1..area.bottom)
        .filter(|y| {
            let (before, now) = (row_of(y - 1), row_of(*y));
            let pairs = before.iter().zip(now).step_by(step);
            is_edge(pairs.filter(|(a, b)| differs(a, b)).count(), looks)
        })
        .collect();
    (columns, rows)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn painted(width: u32, height: u32, color: impl Fn(u32, u32) -> u8) -> Picture {
        let rgba = (0..width * height)
            .flat_map(|n| {
                let gray = color(n % width, n / width);
                [gray, gray, gray, 255]
            })
            .collect();
        Picture::new(width, height, rgba).unwrap()
    }

    /// A sidebar, a toolbar, and below it a list and a page with a line between them.
    fn window() -> Picture {
        painted(400, 300, |x, y| match (x, y) {
            (0 | 399, _) | (_, 0 | 299) => 120,
            // A chosen row in the sidebar, almost as wide.
            (10..90, 120..140) => 90,
            (0..100, _) => 230,
            (_, 0..50) => 245,
            (220..222, _) => 200,
            // Words.
            (230..390, 100..200) if (x / 3 + y / 5) % 3 == 0 => 0,
            _ => 255,
        })
    }

    #[test]
    fn a_window_has_nested_parts() {
        let window = window();
        let parts = |x, y| parts_at(&window, (x, y), 20);
        assert_eq!(parts(50, 200), [Area::new(1, 1, 100, 299)]);
        let right = Area::new(100, 1, 399, 299);
        assert_eq!(parts(300, 20), [right, Area::new(100, 1, 399, 50)]);
        assert_eq!(
            parts(150, 200),
            [
                right,
                Area::new(100, 50, 399, 299),
                Area::new(100, 50, 220, 299)
            ]
        );
        assert_eq!(parts(300, 150).last(), Some(&Area::new(222, 50, 399, 299)));
        // On the line itself, the smallest part is the one that has it.
        assert_eq!(parts(220, 150).last(), Some(&Area::new(100, 50, 399, 299)));
        assert_eq!(parts(400, 0), []);
    }

    #[test]
    fn patterns_and_smooth_colors_have_no_parts() {
        let checkers = painted(
            200,
            200,
            |x, y| if (x / 10 + y / 10) % 2 == 0 { 0 } else { 99 },
        );
        assert_eq!(parts_at(&checkers, (55, 55), 20), []);
        let smooth = painted(200, 200, |x, _| x as u8);
        assert_eq!(parts_at(&smooth, (55, 55), 20), []);
    }

    proptest! {
        #[test]
        fn parts_hold_the_pixel_and_each_other(
            width in 1u32..40, height in 1u32..40, at in (0u32..45, 0u32..45), least in 1u32..9,
            stripes in prop::collection::vec(any::<u8>(), 1..9),
        ) {
            let picture = painted(width, height, |x, y| {
                stripes[(x / 7 + if x > 9 { y / 6 } else { 0 }) as usize % stripes.len()]
            });
            let mut outer = picture.area();
            for part in parts_at(&picture, at, least) {
                prop_assert!(part.width() >= least && part.height() >= least);
                prop_assert_eq!(part.intersect(outer), part);
                prop_assert!(part != outer);
                prop_assert!(part.contains(super::super::geometry::point(at.0 as f32, at.1 as f32)));
                outer = part;
            }
        }
    }
}
