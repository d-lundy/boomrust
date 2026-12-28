//! What has to be right in a video, on every system.

use std::ops::Range;

/// The green window. It is far from the frame's blue and white, also after H.264 has mixed neighbors.
pub const GREEN: [u8; 3] = [30, 90, 40];

/// A picture of a video, as red, green, blue and something else.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl Frame {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let [r, g, b, _] = self.pixels[y * self.width + x];
        [r, g, b]
    }

    /// Fails if one pixel is not the green window.
    #[cfg_attr(target_os = "macos", expect(dead_code))]
    pub fn is_clean(&self, name: &str) {
        let (width, height) = (self.width, self.height);
        // Videos have colors of their own, so the green is a little different, but the same everywhere.
        let green = self.at(width / 2, height / 2);
        assert!(distance(green, GREEN) <= 40, "{name}: {green:?}");
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let far = places.map(|(x, y)| (distance(self.at(x, y), green), (x, y)));
        let (far, place) = far
            .max_by_key(|(far, _)| *far)
            .expect("a picture has pixels");
        println!("  {name}: {width} x {height}, no pixel is off by more than {far} of 255");
        assert!(
            far <= 4,
            "{name}: something else at {place:?}, off by {far}"
        );
    }

    /// Fails if one pixel is not as in a video without a frame. The encoder of macOS changes the edges
    /// of very small videos.
    #[cfg_attr(not(target_os = "macos"), expect(dead_code))]
    pub fn is_like(&self, other: &Self, name: &str) {
        assert_eq!((self.width, self.height), (other.width, other.height));
        let green = self.at(self.width / 2, self.height / 2);
        assert!(distance(green, GREEN) <= 40, "{name}: {green:?}");
        let pairs = self.pixels.iter().zip(&other.pixels);
        let far = pairs.map(|(&[r, g, b, _], &[x, y, z, _])| distance([r, g, b], [x, y, z]));
        let (at, far) = far
            .enumerate()
            .max_by_key(|(_, far)| *far)
            .expect("a picture has pixels");
        let (x, y) = (at % self.width, at / self.width);
        println!(
            "  {name}: {} x {}, off by {far} of 255 at most from a video without a frame",
            self.width, self.height
        );
        // Either of the two can be the wrong one.
        assert!(
            far <= 2,
            "{name}: off by {far} at {x}, {y}: {:?}, and {:?} without a frame",
            self.at(x, y),
            other.at(x, y)
        );
    }

    /// Checks a video that also shows `margin` pixels around the area.
    #[cfg_attr(target_os = "linux", expect(dead_code))]
    pub fn has_frame(&self, name: &str, margin: usize) {
        let (width, height) = (self.width, self.height);
        let green = self.at(width / 2, height / 2);
        assert!(distance(green, GREEN) <= 40, "{name}: {green:?}");
        for (side, places) in [
            ("left", self.places(0..margin, height / 2..height / 2 + 1)),
            (
                "right",
                self.places(width - margin..width, height / 2..height / 2 + 1),
            ),
            ("top", self.places(width / 2..width / 2 + 1, 0..margin)),
            (
                "bottom",
                self.places(width / 2..width / 2 + 1, height - margin..height),
            ),
        ] {
            // H.264 stores one color for four pixels, so a thin line is a mix.
            let blue = places.iter().map(|color| color[2]).max();
            assert!(blue > Some(green[2] + 60), "{name}, {side}: {places:?}");
        }
        println!("  {name}: the frame is there");
    }

    fn places(&self, across: Range<usize>, down: Range<usize>) -> Vec<[u8; 3]> {
        let places = down.flat_map(|y| across.clone().map(move |x| (x, y)));
        places.map(|(x, y)| self.at(x, y)).collect()
    }
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    let differences = (0..3).map(|n| a[n].abs_diff(b[n]));
    differences.max().unwrap_or(0)
}
