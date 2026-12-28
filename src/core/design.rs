//! The shared colors for what is drawn without GPUI: the capture screen, pinned pictures and the frame
//! around a recording. Those of the windows are in `ui/controls.rs`.
//!
//! Everything here lies on a picture of the screen, so it is dark, whatever the system says.

use boomdesign::{Color, DARK, LIGHT};

pub const RAISED: [u8; 3] = parts(DARK.raised);
/// Something see-through can't lie on another picture, so these are mixed with `RAISED` already.
pub const CONTROL: [u8; 3] = over(DARK.control, DARK.raised);
pub const HOVER: [u8; 3] = over(DARK.hover, DARK.raised);
pub const TEXT: [u8; 3] = parts(DARK.text);
pub const ACCENT: [u8; 3] = parts(DARK.accent);
pub const FOCUS: [u8; 3] = parts(DARK.focus);
/// Of the light look, because white on it is easier to see.
pub const DANGER: [u8; 3] = parts(LIGHT.danger);

const fn parts(color: Color) -> [u8; 3] {
    let [_, r, g, b] = color.rgb.to_be_bytes();
    [r, g, b]
}

const fn over(top: Color, below: Color) -> [u8; 3] {
    let (over, mut mixed) = (parts(top), parts(below));
    let mut at = 0;
    while at < 3 {
        let (over, under) = (over[at] as f32, mixed[at] as f32);
        mixed[at] = (under + (over - under) * top.alpha + 0.5) as u8;
        at += 1;
    }
    mixed
}

/// As macOS wants them, from 0 to 1.
pub const fn fractions([r, g, b]: [u8; 3]) -> [f64; 3] {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn see_through_colors_are_mixed() {
        assert_eq!(CONTROL, [0x3f, 0x3f, 0x45]);
        assert_eq!(HOVER, [0x48, 0x48, 0x4d]);
    }
}
