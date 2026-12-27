//! Draws and measures text with Core Text.

use objc2_core_foundation::{
    CFArray, CFAttributedString, CFDictionary, CFIndex, CFRetained, CFString, CFType, CGPoint,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColor, CGColorSpace, CGContext, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontManagerCopyAvailableFontFamilyNames, CTFontSymbolicTraits,
    CTFontUIFontType, CTLine, CTLineBoundsOptions, kCTFontAttributeName,
    kCTFontFamilyNameAttribute, kCTForegroundColorAttributeName,
};

use crate::core::{
    document::{Color, Font},
    render::TextEngine,
};

pub struct SystemText;

/// A font for commands, in which all letters are equally wide.
pub fn fixed_width() -> &'static str {
    "Menlo"
}

struct Lines {
    lines: Vec<(usize, CFRetained<CTLine>)>,
    ascent: f64,
    height: f64,
    /// Room for letters that start left of where they should, as in handwriting.
    left: f64,
}

/// The cursor: its left end and its top, and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub x: f32,
    pub y: f32,
    pub height: f32,
}

const BOLD: CTFontSymbolicTraits = CTFontSymbolicTraits::TraitBold;
const ITALIC: CTFontSymbolicTraits = CTFontSymbolicTraits::TraitItalic;

/// The font without bold or italic, except that the system's font can be bold already.
fn plain_font(font: &Font, size: f64) -> Option<CFRetained<CTFont>> {
    let Some(family) = &font.family else {
        let kind = if font.is_bold {
            CTFontUIFontType::EmphasizedSystem
        } else {
            CTFontUIFontType::System
        };
        // SAFETY: the constant and all arguments are valid.
        return unsafe { CTFont::new_ui_font_for_language(kind, size, None) };
    };
    // SAFETY: the key is a constant of the system and takes a string. A family that is not
    // installed gives another font.
    unsafe {
        let attributes = CFDictionary::<CFString, CFString>::from_slices(
            &[kCTFontFamilyNameAttribute],
            &[&CFString::from_str(family)],
        );
        let descriptor = CTFontDescriptor::with_attributes(attributes.as_opaque());
        Some(CTFont::with_font_descriptor(
            &descriptor,
            size,
            std::ptr::null(),
        ))
    }
}

fn styled(font: &CTFont, style: CTFontSymbolicTraits) -> Option<CFRetained<CTFont>> {
    // SAFETY: the font is valid, and null means no change of shape.
    unsafe { font.copy_with_symbolic_traits(font.size(), std::ptr::null(), style, BOLD | ITALIC) }
}

fn system_font(font: &Font, size: f64) -> Option<CFRetained<CTFont>> {
    let plain = plain_font(font, size)?;
    let mut style = CTFontSymbolicTraits::empty();
    style.set(BOLD, font.is_bold);
    style.set(ITALIC, font.is_italic);
    if style.is_empty() || (font.family.is_none() && !font.is_italic) {
        return Some(plain);
    }
    // Not every family has all styles. Come as close as possible.
    let styles = [style, style & BOLD, style & ITALIC];
    let found = styles
        .into_iter()
        .filter(|style| !style.is_empty())
        .find_map(|style| styled(&plain, style));
    Some(found.unwrap_or(plain))
}

/// The names of all installed fonts that can be chosen, sorted.
pub fn families() -> Vec<String> {
    // SAFETY: the system returns an array of strings.
    let names = unsafe {
        let names = CTFontManagerCopyAvailableFontFamilyNames();
        CFRetained::cast_unchecked::<CFArray<CFString>>(names)
    };
    let mut names: Vec<String> = names
        .iter()
        .map(|name| name.to_string())
        // Hidden ones, which belong to the system.
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

/// Whether the family can be bold, and italic.
pub fn styles(font: &Font) -> (bool, bool) {
    if font.family.is_none() {
        return (true, true);
    }
    let plain = plain_font(font, 12.0);
    let has = |style| {
        plain
            .as_ref()
            .is_some_and(|plain| styled(plain, style).is_some())
    };
    (has(BOLD), has(ITALIC))
}

fn lay_out(text: &str, size: f32, font: &Font, [r, g, b]: Color) -> Option<Lines> {
    let font = system_font(font, f64::from(size))?;
    let channel = |value: u8| f64::from(value) / 255.0;
    let color = CGColor::new_srgb(channel(r), channel(g), channel(b), 1.0);
    // SAFETY: the keys are constants of the system and take exactly these types.
    let attributes = unsafe {
        CFDictionary::<CFString, CFType>::from_slices(
            &[kCTFontAttributeName, kCTForegroundColorAttributeName],
            &[font.as_ref(), color.as_ref()],
        )
    };
    let mut start = 0;
    let mut lines = Vec::new();
    for line in text.split('\n') {
        // SAFETY: the dictionary holds Core Text attributes.
        let line_layout = unsafe {
            let string = CFAttributedString::new(
                None,
                Some(&CFString::from_str(line)),
                Some(attributes.as_opaque()),
            )?;
            CTLine::with_attributed_string(&string)
        };
        lines.push((start, line_layout));
        start += line.len() + 1;
    }
    // SAFETY: the font is valid.
    let (ascent, descent, leading) = unsafe { (font.ascent(), font.descent(), font.leading()) };
    let left = lines.iter().map(|(_, line)| {
        // SAFETY: the line is valid. Without letters, the box is infinitely far away.
        let ink = unsafe { line.bounds_with_options(CTLineBoundsOptions::UseGlyphPathBounds) };
        if ink.origin.x.is_finite() {
            -ink.origin.x
        } else {
            0.0
        }
    });
    // No font needs more, so a broken one can't ask for it.
    let left = left.fold(0.0, f64::max).min(f64::from(size)).ceil();
    Some(Lines {
        left,
        lines,
        ascent: ascent.ceil(),
        height: (ascent.ceil() + descent.ceil() + leading.ceil()).max(1.0),
    })
}

fn width(line: &CTLine) -> f64 {
    let null = std::ptr::null_mut;
    // SAFETY: null means that these measures are not wanted.
    unsafe { line.typographic_bounds(null(), null(), null()) }
}

impl TextEngine for SystemText {
    fn measure(&self, text: &str, size: f32, font: &Font) -> (f32, f32) {
        let Some(layout) = lay_out(text, size, font, [0; 3]) else {
            return (0.0, 0.0);
        };
        let widest = layout.lines.iter().map(|(_, line)| {
            // SAFETY: the line is valid.
            let ink = unsafe { line.bounds_with_options(CTLineBoundsOptions::UseGlyphPathBounds) };
            let right = ink.origin.x + ink.size.width;
            // Slanted letters can reach past their measured width.
            width(line).max(if right.is_finite() { right } else { 0.0 })
        });
        let widest = layout.left + widest.fold(0.0, f64::max) + f64::from(size) * 0.1;
        (
            widest.ceil() as f32,
            (layout.height * layout.lines.len() as f64) as f32,
        )
    }

    fn draw(
        &self,
        text: &str,
        size: f32,
        font: &Font,
        color: Color,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: `pixels` has exactly the size described here and outlives the context.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width as usize,
                height as usize,
                8,
                width as usize * 4,
                CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).as_deref(),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        };
        if let (Some(context), Some(layout)) = (context, lay_out(text, size, font, color)) {
            for (index, (_, line)) in layout.lines.iter().enumerate() {
                let baseline = f64::from(height) - layout.ascent - layout.height * index as f64;
                CGContext::set_text_position(Some(&context), layout.left, baseline);
                // SAFETY: both objects are valid.
                unsafe { line.draw(&context) };
            }
        }
        pixels
    }
}

impl SystemText {
    /// Where the cursor goes for a byte position in the text.
    pub fn caret(&self, text: &str, size: f32, font: &Font, at: usize) -> Caret {
        let none = Caret {
            x: 0.0,
            y: 0.0,
            height: size,
        };
        let Some(layout) = lay_out(text, size, font, [0; 3]) else {
            return none;
        };
        let Some((index, (start, line))) = layout
            .lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (start, _))| *start <= at)
        else {
            return none;
        };
        let units = text[*start..at].encode_utf16().count();
        // SAFETY: null means that the second position is not wanted.
        let x = unsafe { line.offset_for_string_index(units as CFIndex, std::ptr::null_mut()) };
        Caret {
            x: (layout.left + x) as f32,
            y: (layout.height * index as f64) as f32,
            height: layout.height as f32,
        }
    }

    /// The byte position closest to a point.
    pub fn position_at(&self, text: &str, size: f32, font: &Font, x: f32, y: f32) -> usize {
        let Some(layout) = lay_out(text, size, font, [0; 3]) else {
            return 0;
        };
        let row = (f64::from(y) / layout.height).max(0.0) as usize;
        let (start, line) = &layout.lines[row.min(layout.lines.len() - 1)];
        let point = CGPoint {
            x: f64::from(x) - layout.left,
            y: 0.0,
        };
        // SAFETY: the line is valid.
        let units = unsafe { line.string_index_for_position(point) };
        let words = text[*start..].split('\n').next().unwrap_or_default();
        let mut left = units.max(0) as usize;
        for (index, letter) in words.char_indices() {
            if left == 0 {
                return start + index;
            }
            left = left.saturating_sub(letter.len_utf16());
        }
        start + words.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_drawn_inside_its_measured_size() {
        let (width, height) = SystemText.measure("Agj\n日本語", 40.0, &Font::default());
        let (width, height) = (width as u32, height as u32);
        assert!(width > 60 && height > 80);
        let pixels = SystemText.draw(
            "Agj\n日本語",
            40.0,
            &Font::default(),
            [255, 0, 0],
            width,
            height,
        );
        let ink = |y: u32| {
            let row = (y * width * 4) as usize..((y + 1) * width * 4) as usize;
            pixels[row]
                .iter()
                .skip(3)
                .step_by(4)
                .any(|alpha| *alpha > 0)
        };
        assert!(
            (0..height / 2).any(ink),
            "the first line is in the upper half"
        );
        assert!(
            (height / 2..height).any(ink),
            "the second line is in the lower half"
        );
        let solid = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .find(|pixel| pixel[3] == 255)
            .expect("some pixel is fully covered");
        assert_eq!(solid, &[255, 0, 0, 255]);
    }

    #[test]
    fn the_cursor_and_the_mouse_agree() {
        let text = "Hello\nwörld 日本 👩‍👩‍👧!";
        let at = [0, 3, 5, 6, 9, text.len()];
        for at in at {
            let caret = SystemText.caret(text, 30.0, &Font::default(), at);
            let back = SystemText.position_at(text, 30.0, &Font::default(), caret.x, caret.y + 5.0);
            assert_eq!(back, at);
        }
        assert!(SystemText.caret(text, 30.0, &Font::default(), 6).y > 0.0);
        assert_eq!(
            SystemText.position_at("", 30.0, &Font::default(), 50.0, -9.0),
            0
        );
        assert_eq!(
            SystemText.position_at("ab", 30.0, &Font::default(), 9999.0, 9999.0),
            2
        );
    }

    #[test]
    fn a_font_can_be_chosen() {
        let names = families();
        assert!(names.iter().any(|name| name == "Menlo"));
        assert!(names.iter().all(|name| !name.starts_with('.')));
        let font = |family: Option<&str>, is_bold, is_italic| Font {
            family: family.map(Into::into),
            is_bold,
            is_italic,
        };
        let drawn = |font: &Font| {
            let pixels = SystemText.draw("Agj", 40.0, font, [0; 3], 200, 80);
            assert!(pixels.iter().any(|value| *value > 0));
            pixels
        };
        let looks = [
            font(None, false, false),
            font(None, true, false),
            font(None, false, true),
            font(None, true, true),
            font(Some("Menlo"), false, false),
            font(Some("Menlo"), true, false),
            font(Some("Menlo"), false, true),
            font(Some("Menlo"), true, true),
            font(Some("Georgia"), false, false),
        ];
        let all: Vec<_> = looks.iter().map(drawn).collect();
        for (n, one) in all.iter().enumerate() {
            assert!(!all[..n].contains(one), "{:?} looks like another", looks[n]);
        }
        // In a font where all letters are equally wide, they are.
        let menlo = &looks[4];
        let place = |at| SystemText.caret("iiMM", 30.0, menlo, at).x;
        assert!(((place(2) - place(0)) - (place(4) - place(2))).abs() < 0.1);
        // One that is not installed still draws something.
        drawn(&font(Some("No such font"), true, true));
    }

    #[test]
    fn no_installed_font_is_cut_off_at_the_sides() {
        for family in families() {
            let font = Font {
                family: Some(family.as_str().into()),
                is_bold: false,
                is_italic: true,
            };
            let (width, height) = SystemText.measure("fjJ Agf", 40.0, &font);
            let (width, height) = (width as u32, height as u32);
            let pixels = SystemText.draw("fjJ Agf", 40.0, &font, [0; 3], width, height);
            let row = width as usize * 4;
            // The last pixel may be touched softly, but not covered.
            for line in pixels.chunks_exact(row) {
                assert!(line[row - 1] < 200, "{family} is cut off on the right");
            }
        }
    }
}
