//! How a color is written when it is copied.

use std::cmp::Ordering;

use super::{document::Color, settings::color_text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Swift,
}

impl ColorFormat {
    pub const ALL: [Self; 4] = [Self::Hex, Self::Rgb, Self::Hsl, Self::Swift];

    /// What the user reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
            Self::Swift => "Swift",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Rgb => "rgb",
            Self::Hsl => "hsl",
            Self::Swift => "swift",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.key() == key)
    }

    /// The color as style sheets, most drawing programs or programs in Swift read it.
    pub fn write(self, color: Color) -> String {
        match self {
            Self::Hex => self.write_short(color),
            Self::Rgb | Self::Hsl => format!("{}({})", self.key(), self.write_short(color)),
            Self::Swift => {
                let [r, g, b] = color.map(share);
                format!("Color(red: {r:.2}, green: {g:.2}, blue: {b:.2})")
            }
        }
    }

    /// The same without the name of the format, for the little room under the magnifier.
    pub fn write_short(self, color: Color) -> String {
        match self {
            Self::Hex => color_text(color).to_uppercase(),
            Self::Rgb => {
                let [r, g, b] = color;
                format!("{r}, {g}, {b}")
            }
            Self::Hsl => {
                let (hue, saturation, lightness) = hsl(color);
                format!("{hue}, {saturation}%, {lightness}%")
            }
            Self::Swift => {
                let [r, g, b] = color.map(share);
                format!("{r:.2}, {g:.2}, {b:.2}")
            }
        }
    }
}

/// Of the most that a channel can have.
fn share(channel: u8) -> f64 {
    f64::from(channel) / 255.0
}

/// The colors that were picked last, the newest first. They are only in memory.
#[derive(Default)]
pub struct Picked(Vec<Color>);

/// What the menu shows of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub colors: Vec<(String, Color)>,
    /// How well one of the last two can be read on the other.
    pub contrast: Option<String>,
}

impl Picked {
    /// What has room in the main window, in two rows.
    pub const MOST: usize = 12;
    /// More would make the menu long, and nobody finds a color again in it.
    pub const IN_MENU: usize = 8;

    pub fn add(&mut self, color: Color) {
        self.0.retain(|&old| old != color);
        self.0.insert(0, color);
        self.0.truncate(Self::MOST);
    }

    pub fn get(&self, at: usize) -> Option<Color> {
        self.0.get(at).copied()
    }

    pub fn all(&self) -> &[Color] {
        &self.0
    }

    /// Of the last two, as it is copied, such as `4.54:1`.
    pub fn contrast(&self) -> Option<String> {
        let [one, other, ..] = self.0[..] else {
            return None;
        };
        Some(ratio_text(contrast(one, other)))
    }

    pub fn lines(&self, format: ColorFormat) -> Lines {
        let contrast = match self.0[..] {
            [one, other, ..] => {
                let ratio = contrast(one, other);
                let says = verdict(ratio);
                Some(format!(
                    "Contrast of the First Two: {}, {says}",
                    ratio_text(ratio)
                ))
            }
            _ => None,
        };
        Lines {
            colors: self
                .0
                .iter()
                .take(Self::IN_MENU)
                .map(|&color| (format.write(color), color))
                .collect(),
            contrast,
        }
    }
}

/// From 1 for the same color to 21 for black and white, as WCAG 2 defines it.
pub fn contrast(one: Color, other: Color) -> f64 {
    let luminance = |color: Color| {
        let [r, g, b] = color.map(|channel| {
            let channel = f64::from(channel) / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// Never rounded up: 4.499 is not enough for text, so it must not look like 4.5.
pub fn ratio_text(ratio: f64) -> String {
    // The tiny part makes up for what the computer loses, so that black on white is 21.
    let hundredths = (ratio * 100.0 + 1e-6).floor() as u32;
    let (whole, part) = (hundredths / 100, hundredths % 100);
    match part {
        0 => format!("{whole}:1"),
        part if part % 10 == 0 => format!("{whole}.{}:1", part / 10),
        part => format!("{whole}.{part:02}:1"),
    }
}

/// The limits of WCAG 2 for text, in words.
fn verdict(ratio: f64) -> &'static str {
    match ratio {
        7.0.. => "Very Good for Text",
        4.5.. => "Good for Text",
        3.0.. => "Only for Large Text",
        _ => "Too Low for Text",
    }
}

/// The same for somebody who does not know these limits.
pub fn says(ratio: f64) -> &'static str {
    match ratio {
        7.0.. => "very easy to read",
        4.5.. => "easy to read",
        3.0.. => "only for large text",
        _ => "hard to read",
    }
}

/// How many shades a color has. It is the one in the middle itself.
pub const SHADES: usize = 11;

/// From nearly white to nearly black.
pub fn shades(color: Color) -> [Color; SHADES] {
    const STEPS: [f64; SHADES / 2] = [0.17, 0.34, 0.51, 0.68, 0.85];
    let half = SHADES / 2;
    std::array::from_fn(|at| {
        let (to, step) = match at.cmp(&half) {
            Ordering::Less => (255.0, STEPS[half - 1 - at]),
            Ordering::Equal => return color,
            Ordering::Greater => (0.0, STEPS[at - half - 1]),
        };
        color.map(|channel| {
            let channel = f64::from(channel);
            (channel + (to - channel) * step).round() as u8
        })
    })
}

/// For the line of a message: `2f6feb ff0000`.
pub fn to_words(colors: &[Color]) -> String {
    let words: Vec<_> = colors.iter().map(|&color| color_text(color)).collect();
    words.join(" ").replace('#', "")
}

pub fn from_words(words: &str) -> Option<Vec<Color>> {
    let all = words.split(' ').filter(|word| !word.is_empty());
    all.take(Picked::MOST + 1)
        .map(|word| {
            let number = u32::from_str_radix(word, 16).ok();
            let [0, r, g, b] = number
                .filter(|_| word.len() == 6 && !word.starts_with('+'))?
                .to_be_bytes()
            else {
                return None;
            };
            Some([r, g, b])
        })
        .collect()
}

/// A small square in the color, as RGBA. Its edge can be seen on light and on dark menus.
pub fn swatch([r, g, b]: Color, side: u32) -> Vec<u8> {
    let is_edge = |at: u32| at == 0 || at + 1 == side;
    let mut pixels = Vec::new();
    for y in 0..side {
        for x in 0..side {
            pixels.extend(if is_edge(x) || is_edge(y) {
                [128, 128, 128, 255]
            } else {
                [r, g, b, 255]
            });
        }
    }
    pixels
}

/// Degrees and two percentages, in whole numbers.
fn hsl(color: Color) -> (u32, u32, u32) {
    let [r, g, b] = color.map(|channel| f64::from(channel) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (sum, range) = (most + least, most - least);
    if range == 0.0 {
        return (0, 0, (sum * 50.0).round() as u32);
    }
    let saturation = range / (1.0 - (sum - 1.0).abs());
    let sixth = if most == r {
        (g - b) / range
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let hue = (sixth * 60.0).rem_euclid(360.0).round() as u32 % 360;
    (
        hue,
        (saturation * 100.0).round() as u32,
        (sum * 50.0).round() as u32,
    )
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn colors_are_written_like_in_style_sheets() {
        for (color, hex, rgb, hsl) in [
            ([0; 3], "#000000", "rgb(0, 0, 0)", "hsl(0, 0%, 0%)"),
            (
                [255, 255, 255],
                "#FFFFFF",
                "rgb(255, 255, 255)",
                "hsl(0, 0%, 100%)",
            ),
            (
                [255, 0, 0],
                "#FF0000",
                "rgb(255, 0, 0)",
                "hsl(0, 100%, 50%)",
            ),
            (
                [47, 111, 235],
                "#2F6FEB",
                "rgb(47, 111, 235)",
                "hsl(220, 82%, 55%)",
            ),
            (
                [128, 128, 0],
                "#808000",
                "rgb(128, 128, 0)",
                "hsl(60, 100%, 25%)",
            ),
            // Rounds to 360, which is 0.
            (
                [255, 0, 1],
                "#FF0001",
                "rgb(255, 0, 1)",
                "hsl(0, 100%, 50%)",
            ),
        ] {
            let written = ColorFormat::ALL.map(|format| format.write(color));
            assert_eq!(written[..3], [hex, rgb, hsl]);
        }
        let (color, swift) = ([47, 111, 235], ColorFormat::Swift);
        assert_eq!(
            swift.write(color),
            "Color(red: 0.18, green: 0.44, blue: 0.92)"
        );
        assert_eq!(swift.write_short(color), "0.18, 0.44, 0.92");
    }

    #[test]
    fn the_last_colors_are_kept_once_and_not_all() {
        let mut picked = Picked::default();
        assert_eq!(picked.lines(ColorFormat::Hex), Lines::default());
        assert_eq!((picked.get(0), picked.contrast()), (None, None));
        for channel in 0..14 {
            picked.add([channel; 3]);
        }
        picked.add([5; 3]);
        let colors: Vec<_> = (0..20).map_while(|at| picked.get(at)).collect();
        let kept = [5, 13, 12, 11, 10, 9, 8, 7, 6, 4, 3, 2];
        assert_eq!(colors, kept.map(|channel| [channel; 3]));
        assert_eq!(picked.all(), colors);
        assert_eq!(from_words(&to_words(&colors)), Some(colors));
        let lines = picked.lines(ColorFormat::Rgb);
        assert_eq!(lines.colors[0], ("rgb(5, 5, 5)".into(), [5; 3]));
        assert_eq!(lines.colors.len(), Picked::IN_MENU);
    }

    #[test]
    fn only_colors_are_read() {
        assert_eq!(from_words(""), Some(vec![]));
        assert_eq!(from_words("2f6feb"), Some(vec![[47, 111, 235]]));
        for wrong in ["12345", "1234567", "00gg00", "+12345", "012345 x"] {
            assert_eq!(from_words(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn shades_go_from_light_to_dark() {
        let color = [134, 184, 207];
        let all = shades(color);
        assert_eq!(all[SHADES / 2], color);
        let sums = all.map(|shade| shade.map(u32::from).iter().sum::<u32>());
        assert!(sums.is_sorted_by(|one, next| one > next), "{sums:?}");
        assert!(sums[0] > 700 && sums[SHADES - 1] < 100);
        // Nothing is lighter than white.
        assert_eq!(shades([255; 3])[0], [255; 3]);
    }

    #[test]
    fn the_words_fit_the_numbers() {
        for (gray, words) in [
            (0x40, "very easy to read"),
            (0x76, "easy to read"),
            (0x77, "only for large text"),
            (0x95, "hard to read"),
        ] {
            assert_eq!(says(contrast([gray; 3], [255; 3])), words);
        }
    }

    #[test]
    fn contrast_is_what_wcag_says() {
        const WHITE: Color = [255; 3];
        for (one, other, line, copied) in [
            ([0; 3], WHITE, "21:1, Very Good for Text", "21:1"),
            (WHITE, WHITE, "1:1, Too Low for Text", "1:1"),
            // The two grays right at the limit for text.
            ([0x76; 3], WHITE, "4.54:1, Good for Text", "4.54:1"),
            ([0x77; 3], WHITE, "4.47:1, Only for Large Text", "4.47:1"),
            ([0x59; 3], WHITE, "7:1, Very Good for Text", "7:1"),
            ([255, 0, 0], WHITE, "3.99:1, Only for Large Text", "3.99:1"),
            ([0x95; 3], WHITE, "2.99:1, Too Low for Text", "2.99:1"),
        ] {
            let ratio = contrast(one, other);
            assert_eq!(format!("{}, {}", ratio_text(ratio), verdict(ratio)), line);
            assert_eq!(ratio_text(contrast(other, one)), copied);
        }
        let mut picked = Picked::default();
        picked.add([0; 3]);
        assert_eq!(picked.lines(ColorFormat::Hex).contrast, None);
        picked.add(WHITE);
        assert_eq!(picked.contrast().as_deref(), Some("21:1"));
        let line = picked.lines(ColorFormat::Hex).contrast.unwrap();
        assert_eq!(line, "Contrast of the First Two: 21:1, Very Good for Text");
    }

    #[test]
    fn a_swatch_has_an_edge() {
        let pixels = swatch([1, 2, 3], 16);
        assert_eq!(pixels.len(), 16 * 16 * 4);
        assert_eq!(pixels[..4], [128, 128, 128, 255]);
        let middle = (8 * 16 + 8) * 4;
        assert_eq!(pixels[middle..middle + 4], [1, 2, 3, 255]);
    }

    proptest! {
        #[test]
        fn an_hsl_color_is_nearly_the_same_color(color in any::<[u8; 3]>()) {
            let (hue, saturation, lightness) = hsl(color);
            prop_assert!(hue < 360 && saturation <= 100 && lightness <= 100);
            // The formula of CSS Color 4 for the way back.
            let (saturation, lightness) = (f64::from(saturation) / 100.0, f64::from(lightness) / 100.0);
            let back = [0.0, 8.0, 4.0].map(|n| {
                let k = (n + f64::from(hue) / 30.0) % 12.0;
                let a = saturation * lightness.min(1.0 - lightness);
                (lightness - a * (k - 3.0f64).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
            });
            for (channel, back) in color.into_iter().zip(back) {
                // As much as whole numbers can lose.
                prop_assert!((f64::from(channel) - back).abs() <= 5.0, "{color:?} {back}");
            }
        }
    }
}
