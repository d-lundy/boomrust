//! Draws the icons in `ui::icons`. They are written in the part of SVG that Lucide uses: paths, circles,
//! rectangles and lines on a grid of 24. A library for all of SVG would also bring fonts and the shaping
//! of text, which is a tenth of boomrust.

use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Stroke, Transform};

const GRID: f32 = 24.0;

/// How much the icon covers each pixel of a `side` x `side` square. `None` if it can't be read.
pub fn draw(shapes: &str, side: u32) -> Option<Vec<u8>> {
    let mut mask = Mask::new(side, side)?;
    let scale = side as f32 / GRID;
    let grid = Transform::from_scale(scale, scale);
    let stroke = Stroke {
        width: 2.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    for shape in shapes.split_terminator("/>") {
        let (path, is_filled) = read_shape(shape.strip_prefix('<')?)?;
        if is_filled {
            mask.fill_path(&path, FillRule::Winding, true, grid);
        }
        let line = path.stroke(&stroke, scale)?;
        mask.fill_path(&line, FillRule::Winding, true, grid);
    }
    Some(mask.take())
}

/// One shape without its brackets, and whether it is filled.
fn read_shape(shape: &str) -> Option<(Path, bool)> {
    let (kind, attributes) = shape.split_once(' ')?;
    let text = |name: &str| {
        let mut parts = attributes.split('"');
        while let (Some(key), Some(value)) = (parts.next(), parts.next()) {
            if key.trim().strip_suffix('=') == Some(name) {
                return Some(value);
            }
        }
        None
    };
    let number = |name| text(name)?.parse::<f32>().ok();
    let mut path = PathBuilder::new();
    match kind {
        "path" => read_path(text("d")?, &mut path)?,
        "circle" => path.push_circle(number("cx")?, number("cy")?, number("r")?),
        "line" => {
            path.move_to(number("x1")?, number("y1")?);
            path.line_to(number("x2")?, number("y2")?);
        }
        "rect" => {
            let (x, y, r) = (number("x")?, number("y")?, number("rx")?);
            let (right, bottom) = (x + number("width")?, y + number("height")?);
            let mut corner = |from: (f32, f32), to| {
                if path.is_empty() {
                    path.move_to(from.0, from.1);
                } else {
                    path.line_to(from.0, from.1);
                }
                arc(&mut path, from, [r, r, 0.0], (false, true), to);
            };
            corner((right - r, y), (right, y + r));
            corner((right, bottom - r), (right - r, bottom));
            corner((x + r, bottom), (x, bottom - r));
            corner((x, y + r), (x + r, y));
            path.close();
        }
        _ => return None,
    }
    Some((path.finish()?, text("fill").is_some()))
}

/// What a path is written in: numbers without a space where none is needed, as in `2-.91`.
struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start_matches([' ', ',']);
    }

    fn command(&mut self) -> Option<char> {
        self.skip();
        let letter = self.0.chars().next()?;
        letter.is_ascii_alphabetic().then(|| {
            self.0 = &self.0[1..];
            letter
        })
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut has_point = false;
        let is_part = |(at, letter): (usize, char)| match letter {
            '-' => at == 0,
            '.' => !std::mem::replace(&mut has_point, true),
            _ => letter.is_ascii_digit(),
        };
        let mut is_part = is_part;
        let end = self.0.char_indices().find(|part| !is_part(*part));
        let (number, rest) = self.0.split_at(end.map_or(self.0.len(), |(at, _)| at));
        self.0 = rest;
        number.parse().ok()
    }

    /// The two of an arc are a single digit each, and the next number may follow at once.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let is_set = self.0.starts_with('1');
        self.0 = self.0.strip_prefix(['0', '1'])?;
        Some(is_set)
    }
}

fn read_path(text: &str, path: &mut PathBuilder) -> Option<()> {
    let mut reader = Reader(text);
    let (mut start, mut at) = ((0.0, 0.0), (0.0, 0.0));
    // The second handle of the curve before, which `s` mirrors.
    let mut handle = None;
    let mut command = None;
    loop {
        match reader.command() {
            Some(letter) => command = Some(letter),
            None if reader.0.is_empty() => return Some(()),
            // More numbers after a move are lines.
            None => {
                command = Some(match command? {
                    'M' => 'L',
                    'm' => 'l',
                    'z' | 'Z' => return None,
                    other => other,
                });
            }
        }
        let command = command?;
        let from = if command.is_ascii_lowercase() {
            at
        } else {
            (0.0, 0.0)
        };
        let point =
            |reader: &mut Reader| Some((from.0 + reader.number()?, from.1 + reader.number()?));
        let before = handle.take();
        let old = at;
        match command.to_ascii_lowercase() {
            'm' => {
                at = point(&mut reader)?;
                start = at;
                path.move_to(at.0, at.1);
                continue;
            }
            'z' => {
                at = start;
                path.close();
                continue;
            }
            'l' => at = point(&mut reader)?,
            'h' => at.0 = from.0 + reader.number()?,
            'v' => at.1 = from.1 + reader.number()?,
            letter @ ('c' | 's') => {
                let first = match (letter, before) {
                    ('c', _) => point(&mut reader)?,
                    (_, Some((x, y))) => (2.0 * at.0 - x, 2.0 * at.1 - y),
                    _ => at,
                };
                let second = point(&mut reader)?;
                at = point(&mut reader)?;
                handle = Some(second);
                path.cubic_to(first.0, first.1, second.0, second.1, at.0, at.1);
                continue;
            }
            'a' => {
                let shape = [reader.number()?, reader.number()?, reader.number()?];
                let flags = (reader.flag()?, reader.flag()?);
                at = point(&mut reader)?;
                arc(path, old, shape, flags, at);
                continue;
            }
            _ => return None,
        }
        path.line_to(at.0, at.1);
    }
}

/// A part of an ellipse, as the SVG standard describes it (appendix B.2.4). `shape` has the two radii and
/// how far it is turned, in degrees.
fn arc(
    path: &mut PathBuilder,
    from: (f32, f32),
    shape: [f32; 3],
    (is_large, is_clockwise): (bool, bool),
    to: (f32, f32),
) {
    let [mut wide, mut high, turned] = shape.map(f64::from);
    let [x1, y1, x2, y2] = [from.0, from.1, to.0, to.1].map(f64::from);
    if wide == 0.0 || high == 0.0 || from == to {
        path.line_to(to.0, to.1);
        return;
    }
    let (sin, cos) = turned.to_radians().sin_cos();
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Too small to reach both ends: as large as needed.
    let needed = (x / wide).powi(2) + (y / high).powi(2);
    if needed > 1.0 {
        wide *= needed.sqrt();
        high *= needed.sqrt();
    }
    let below = (wide * y).powi(2) + (high * x).powi(2);
    let away = (((wide * high).powi(2) - below) / below).max(0.0).sqrt();
    let away = if is_large == is_clockwise {
        -away
    } else {
        away
    };
    let (cx, cy) = (away * wide * y / high, -away * high * x / wide);
    let start = ((y - cy) / high).atan2((x - cx) / wide);
    let end = ((-y - cy) / high).atan2((-x - cx) / wide);
    let full = std::f64::consts::TAU;
    let sweep = match is_clockwise {
        true => (end - start).rem_euclid(full),
        false => -(start - end).rem_euclid(full),
    };
    let (middle_x, middle_y) = (
        cos * cx - sin * cy + (x1 + x2) / 2.0,
        sin * cx + cos * cy + (y1 + y2) / 2.0,
    );
    let place = |x: f64, y: f64| {
        let (x, y) = (x * wide, y * high);
        let (x, y) = (middle_x + cos * x - sin * y, middle_y + sin * x + cos * y);
        (x as f32, y as f32)
    };
    // One curve for each quarter is exact enough.
    let parts = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-6)
        .ceil()
        .max(1.0);
    let step = sweep / parts;
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    for part in 0..parts as u32 {
        let (sin_a, cos_a) = (start + step * f64::from(part)).sin_cos();
        let (sin_b, cos_b) = (start + step * f64::from(part + 1)).sin_cos();
        let first = place(cos_a - reach * sin_a, sin_a + reach * cos_a);
        let second = place(cos_b + reach * sin_b, sin_b - reach * cos_b);
        let end = place(cos_b, sin_b);
        path.cubic_to(first.0, first.1, second.0, second.1, end.0, end.1);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::ui::icons;

    /// How the library for all of SVG draws it.
    fn right(shapes: &str, side: u32) -> Vec<u8> {
        let text = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>"##
        );
        let tree = resvg::usvg::Tree::from_str(&text, &Default::default()).unwrap();
        let mut picture = tiny_skia::Pixmap::new(side, side).unwrap();
        let scale = side as f32 / GRID;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut picture.as_mut(),
        );
        picture.pixels().iter().map(|pixel| pixel.alpha()).collect()
    }

    #[test]
    fn every_icon_looks_as_it_should() {
        for (name, shapes) in icons::ALL {
            for side in [13, 16, 18, 27, 36, 96] {
                let ours = draw(shapes, side).unwrap_or_else(|| panic!("{name} can't be read"));
                assert!(ours.iter().any(|part| *part > 100), "{name} is empty");
                let right = right(shapes, side);
                let far = ours.iter().zip(&right).map(|(a, b)| a.abs_diff(*b));
                // A pixel at an edge may differ. A missing dot would be 255 off.
                let most = far.clone().max();
                assert!(most <= Some(96), "{name} at {side}: off by {most:?}");
                let all: u32 = far.map(u32::from).sum();
                assert!(all <= side * 60, "{name} at {side}: off by {all} in all");
            }
        }
    }

    #[test]
    fn curves_and_flags_are_read_as_the_standard_says() {
        for shapes in [
            r#"<path d="M3 12s3-7 9-7 9 7 9 7-3 7-9 7-9-7-9-7"/>"#,
            r#"<path d="M4 12a8 4 30 1 0 9-3 8 4 30 011 2"/>"#,
            r#"<path d="M4 4 8 9 12 4m2 2 4 4 2-5v9H6z"/>"#,
            r#"<path d="M2 12a1 1 0 0 1 20 0"/>"#,
        ] {
            let far = |(a, b): (&u8, &u8)| a.abs_diff(*b);
            let (ours, right) = (draw(shapes, 48).unwrap(), right(shapes, 48));
            let far = ours.iter().zip(&right).map(far).max().unwrap();
            assert!(far <= 12, "{shapes}: off by {far}");
        }
    }

    #[test]
    fn what_is_no_icon_gives_none() {
        for shapes in [
            "path",
            "<text x=\"1\"/>",
            "<path d=\"M1\"/>",
            "<path d=\"M1 1q2 2 3 3\"/>",
            "<path d=\"M1 1zz3\"/>",
            "<path d=\"\"/>",
            "<circle cx=\"1\"/>",
        ] {
            assert_eq!(draw(shapes, 16), None, "{shapes}");
        }
        assert_eq!(draw("", 0), None);
    }

    proptest! {
        #[test]
        fn nothing_breaks_it(path in "[MmLlHhVvCcSsAaZz0-9., -]{0,60}", side in 0u32..40) {
            let _ = draw(&format!(r#"<path d="{path}"/>"#), side);
        }
    }
}
