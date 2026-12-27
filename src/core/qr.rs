//! Draws QR codes, and finds them in a picture for the systems that can't do that themselves.

use rqrr::PreparedImage;

use super::picture::Picture;

/// A code with a white border, as large as fits into a square of that many pixels. `None` if there is too
/// much text for a code, or for that many pixels.
pub fn code(text: &str, pixels: u32) -> Option<Picture> {
    // Readers need this much around it.
    const BORDER: usize = 4;
    // Fewer squares are easier to read from a screen than more of them with corrections.
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low).ok()?;
    let square = pixels as usize / (code.size() as usize + 2 * BORDER);
    (square > 0).then(|| paint(&code, square, BORDER, [0, 255]))
}

/// `square` is the width of each square, and `border` counts squares.
fn paint(
    code: &qrcodegen::QrCode,
    square: usize,
    border: usize,
    [dark, light]: [u8; 2],
) -> Picture {
    let side = (code.size() as usize + 2 * border) * square;
    let at = |place: usize| (place / square) as i32 - border as i32;
    let rgba = (0..side * side)
        .flat_map(|n| {
            let is_dark = code.get_module(at(n % side), at(n / side));
            let gray = if is_dark { dark } else { light };
            [gray, gray, gray, 255]
        })
        .collect();
    Picture::new(side as u32, side as u32, rgba).expect("a square with all its pixels")
}

/// What each code says, from top to bottom.
pub fn codes(picture: &Picture) -> Vec<String> {
    let light = |inverted| find(picture, inverted);
    let found = light(false);
    if !found.is_empty() {
        return found;
    }
    // In dark windows, some are light on dark.
    light(true)
}

fn find(picture: &Picture, inverted: bool) -> Vec<String> {
    let (width, height) = picture.size();
    let (width, height) = (width as usize, height as usize);
    // Below this, the smallest code would have less than one pixel for each of its squares.
    const SMALLEST: usize = 21;
    if width < SMALLEST || height < SMALLEST {
        return Vec::new();
    }
    let pixels = picture.rgba();
    // A code can reach the edge of what the user selected, but needs a light border to be found.
    const BORDER: usize = 4;
    // On a screen, a square of a code can be a single pixel.
    let zoom = if width.max(height) < 800 { 3 } else { 1 };
    let across = (width + 2 * BORDER) * zoom;
    let down = (height + 2 * BORDER) * zoom;
    let gray = |x: usize, y: usize| {
        let (x, y) = (
            (x / zoom).wrapping_sub(BORDER),
            (y / zoom).wrapping_sub(BORDER),
        );
        if x >= width || y >= height {
            return 255;
        }
        let at = (y * width + x) * 4;
        let [r, g, b, a] = [0, 1, 2, 3].map(|channel| u32::from(pixels[at + channel]));
        let light = (r * 54 + g * 183 + b * 19) >> 8;
        // Behind clear pixels, there is white paper.
        let light = (light * a + 255 * (255 - a)) / 255;
        if inverted {
            255 - light as u8
        } else {
            light as u8
        }
    };
    let mut prepared = PreparedImage::prepare_from_greyscale(across, down, gray);
    let mut found: Vec<_> = prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| {
            let mut bytes = Vec::new();
            grid.decode_to(&mut bytes).ok()?;
            let place = (grid.bounds[0].y, grid.bounds[0].x);
            Some((place, String::from_utf8_lossy(&bytes).into_owned()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, code)| code).collect()
}

/// A picture of a code, whose squares have `square` pixels, with a border of `border` squares.
#[cfg(test)]
pub fn draw(text: &str, square: usize, border: usize, is_dark: bool) -> Picture {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).unwrap();
    let colors = if is_dark { [240, 20] } else { [20, 240] };
    paint(&code, square, border, colors)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn codes_are_read_as_screens_show_them() {
        let long = "https://example.com/".repeat(12);
        for text in ["https://example.com/?a=1&b=ü", "日本語", &long] {
            for square in 1..=6 {
                for (border, is_dark) in [(4, false), (1, false), (0, false), (4, true)] {
                    let picture = draw(text, square, border, is_dark);
                    assert_eq!(codes(&picture), [text], "{square} {border} {is_dark}");
                }
            }
        }
    }

    #[test]
    fn a_shown_code_can_be_read() {
        for text in ["a", "https://example.com/?a=1&b=ü", &"long ".repeat(400)] {
            let picture = code(text, 700).unwrap();
            assert!(picture.size().0 <= 700);
            assert_eq!(codes(&picture), [text]);
        }
        assert_eq!(code(&"x".repeat(3000), 700), None);
        assert_eq!(code("x", 20), None);
    }

    #[test]
    fn several_codes_come_from_top_to_bottom() {
        let (a, b) = (draw("first", 4, 4, false), draw("second", 4, 4, false));
        let mut rgba = a.rgba().to_vec();
        rgba.extend(b.rgba());
        let (width, height) = a.size();
        assert_eq!(b.size(), (width, height));
        let both = Picture::new(width, height * 2, rgba).unwrap();
        assert_eq!(codes(&both), ["first", "second"]);
    }

    #[test]
    fn other_pictures_have_none() {
        for (width, height) in [(1, 1), (20, 500), (300, 200)] {
            let rgba = vec![255; (width * height * 4) as usize];
            assert!(codes(&Picture::new(width, height, rgba).unwrap()).is_empty());
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        #[test]
        fn a_damaged_code_is_read_or_not(spots in prop::collection::vec((0usize..116, 0usize..116), 0..40)) {
            let mut rgba = draw("https://example.com", 4, 2, false).into_rgba();
            for (x, y) in spots {
                let at = (y * 116 + x) * 4;
                rgba[at..at + 3].fill(128);
            }
            for code in codes(&Picture::new(116, 116, rgba).unwrap()) {
                prop_assert_eq!(code, "https://example.com");
            }
        }
    }
}
