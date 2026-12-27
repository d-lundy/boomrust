//! boomrust's own mark: a flash inside the four corners of a selection.

use tiny_skia::{FillRule, Mask, PathBuilder, Stroke, Transform};

/// How much the mark covers each pixel of a `size` x `size` square.
pub fn draw(size: u32) -> Vec<u8> {
    let Some(mut mask) = Mask::new(size, size) else {
        return Vec::new();
    };
    let middle = size as f32 / 2.0;
    let unit = size as f32 / 36.0;
    let mut paths = vec![PathBuilder::from_circle(middle, middle, 5.0 * unit)];
    let stroke = Stroke {
        width: 2.8 * unit,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Stroke::default()
    };
    let mut line = |points: &[(f32, f32)]| {
        let mut path = PathBuilder::new();
        for (n, (x, y)) in points.iter().enumerate() {
            let (x, y) = (middle + x * unit, middle + y * unit);
            if n == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        paths.push(path.finish().and_then(|path| path.stroke(&stroke, 1.0)));
    };
    for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        line(&[(x * 9.5, y * 9.5), (x * 13.0, y * 13.0)]);
    }
    for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        line(&[
            (x * 8.5, y * 14.0),
            (x * 14.0, y * 14.0),
            (x * 14.0, y * 8.5),
        ]);
    }
    for path in paths.iter().flatten() {
        mask.fill_path(path, FillRule::Winding, true, Transform::identity());
    }
    mask.data().to_vec()
}

/// The same with a dot in the lower right corner, for while the computer is kept awake. The dot has a
/// clear ring around it, so that it can be seen in one color, too.
pub fn draw_with_dot(size: u32) -> Vec<u8> {
    let mut mark = draw(size);
    let unit = size as f32 / 36.0;
    let middle = size as f32 / 2.0 + 10.5 * unit;
    let circle = |radius: f32| {
        let mut mask = Mask::new(size, size)?;
        let path = PathBuilder::from_circle(middle, middle, radius * unit)?;
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        Some(mask)
    };
    if let (Some(ring), Some(dot)) = (circle(9.0), circle(6.3)) {
        let around = ring.data().iter().zip(dot.data());
        for (pixel, (ring, dot)) in mark.iter_mut().zip(around) {
            let kept = u16::from(*pixel) * u16::from(255 - ring) / 255;
            *pixel = dot.saturating_add(kept as u8);
        }
    }
    mark
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mark_has_a_solid_middle_and_clear_corners() {
        let mark = super::draw(36);
        assert_eq!(mark.len(), 36 * 36);
        assert_eq!((mark[0], mark[18 * 36 + 18]), (0, 255));
        let dotted = super::draw_with_dot(36);
        assert_eq!(dotted[28 * 36 + 28], 255);
        // The ring takes the lower right corner away, the others stay.
        assert_eq!((mark[32 * 36 + 20], dotted[32 * 36 + 20]), (0, 0));
        assert_eq!(dotted[4 * 36 + 4], mark[4 * 36 + 4]);
    }
}
