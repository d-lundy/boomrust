//! How a color is written when it is copied.

use super::{document::Color, settings::color_text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
}

impl ColorFormat {
    pub const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Hsl];

    /// What the user reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Rgb => "rgb",
            Self::Hsl => "hsl",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.key() == key)
    }

    /// The color as style sheets and most drawing programs read it.
    pub fn write(self, color: Color) -> String {
        match self {
            Self::Hex => self.write_short(color),
            Self::Rgb | Self::Hsl => format!("{}({})", self.key(), self.write_short(color)),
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
        }
    }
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
            ([0, 0, 0], "#000000", "rgb(0, 0, 0)", "hsl(0, 0%, 0%)"),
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
            assert_eq!(written, [hex, rgb, hsl]);
        }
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
