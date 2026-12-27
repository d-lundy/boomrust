//! The area that was selected last on each display, as a small text file.
//!
//! Each line is a display's name, then left, top, width and height in pixels.

use super::selection::PixelRect;

/// Displays that were not used for a long time are forgotten.
const MOST: usize = 16;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastAreas(Vec<(String, PixelRect)>);

impl LastAreas {
    /// Skips lines that make no sense.
    pub fn parse(text: &str) -> Self {
        let mut areas = Self::default();
        for line in text.lines().take(MOST) {
            let mut words = line.split(' ');
            let name = words.next().unwrap_or_default();
            let numbers: Vec<u32> = words.map_while(|word| word.parse().ok()).collect();
            if let [x, y, width, height] = numbers[..]
                && !name.is_empty()
                && width > 0
                && height > 0
                && areas.get(name).is_none()
            {
                let area = PixelRect {
                    x,
                    y,
                    width,
                    height,
                };
                areas.0.push((name.into(), area));
            }
        }
        areas
    }

    pub fn get(&self, display: &str) -> Option<PixelRect> {
        let known = self.0.iter().find(|(name, _)| name == display);
        known.map(|(_, area)| *area)
    }

    /// `display` must not have spaces.
    pub fn set(&mut self, display: &str, area: PixelRect) {
        self.0.retain(|(name, _)| name != display);
        self.0.insert(0, (display.into(), area));
        self.0.truncate(MOST);
    }

    pub fn to_text(&self) -> String {
        let line = |(name, area): &(String, PixelRect)| {
            let PixelRect {
                x,
                y,
                width,
                height,
            } = area;
            format!("{name} {x} {y} {width} {height}\n")
        };
        self.0.iter().map(line).collect()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn areas_survive_and_broken_text_does_no_harm(
            areas in prop::collection::vec(("[a-c0-9-]{1,3}", any::<(u32, u32)>(), 1u32.., 1u32..), 0..30),
            text in any::<String>(),
        ) {
            let mut last = LastAreas::parse(&text);
            for (name, (x, y), width, height) in areas {
                let area = PixelRect { x, y, width, height };
                last.set(&name, area);
                prop_assert_eq!(last.get(&name), Some(area));
                prop_assert!(last.0.len() <= MOST);
            }
            prop_assert_eq!(LastAreas::parse(&last.to_text()), last);
        }
    }
}
