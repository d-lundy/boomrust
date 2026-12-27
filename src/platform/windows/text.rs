//! Draws and measures text with DirectWrite.

use std::cell::OnceCell;

use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL,
                DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_WEIGHT_NORMAL, DWRITE_HIT_TEST_METRICS,
                DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_TEXT_METRICS,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
                IDWriteFontCollection, IDWriteFontFamily, IDWriteTextLayout,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
    core::{BOOL, HSTRING, PCWSTR, Result, w},
};
use windows_numerics::Vector2;

use super::paint::Canvas;
use crate::core::{
    document::{Color, Font},
    render::TextEngine,
};

pub struct SystemText;

/// A font for commands, in which all letters are equally wide.
pub fn fixed_width() -> &'static str {
    "Consolas"
}

/// The cursor: its left end and its top, and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub x: f32,
    pub y: f32,
    pub height: f32,
}

struct Tools {
    write: IDWriteFactory,
    fonts: IDWriteFontCollection,
    draw: ID2D1Factory,
}

thread_local! {
    static TOOLS: OnceCell<Option<Tools>> = const { OnceCell::new() };
}

fn with_tools<R>(run: impl FnOnce(&Tools) -> Result<R>) -> Option<R> {
    TOOLS.with(|tools| {
        let tools = tools.get_or_init(|| {
            // SAFETY: plain values.
            unsafe {
                let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
                let mut fonts = None;
                write.GetSystemFontCollection(&mut fonts, false).ok()?;
                let draw = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
                Some(Tools {
                    write,
                    fonts: fonts?,
                    draw,
                })
            }
        });
        run(tools.as_ref()?).ok()
    })
}

struct Layout {
    layout: IDWriteTextLayout,
    height: f32,
    lines: usize,
    /// Room for letters that start left of where they should, as in handwriting.
    left: f32,
    /// How far the letters reach, with that room.
    width: f32,
}

/// What the system uses itself, if nothing or something unknown was chosen.
const USUAL: PCWSTR = w!("Segoe UI");

impl Tools {
    /// Where a family is in the list of the system.
    fn find(&self, name: PCWSTR) -> Option<IDWriteFontFamily> {
        let (mut at, mut exists) = (0, BOOL(0));
        // SAFETY: the name ends with a zero.
        unsafe {
            self.fonts.FindFamilyName(name, &mut at, &mut exists).ok()?;
            exists
                .as_bool()
                .then(|| self.fonts.GetFontFamily(at).ok())?
        }
    }

    fn lay_out(&self, text: &str, size: f32, font: &Font) -> Result<Layout> {
        let weight = match font.is_bold {
            true => DWRITE_FONT_WEIGHT_BOLD,
            false => DWRITE_FONT_WEIGHT_NORMAL,
        };
        let style = match font.is_italic {
            true => DWRITE_FONT_STYLE_ITALIC,
            false => DWRITE_FONT_STYLE_NORMAL,
        };
        let chosen = font.family.as_deref().map(HSTRING::from);
        let chosen = chosen.as_ref().map(|name| PCWSTR(name.as_ptr()));
        let found = chosen.and_then(|name| Some((name, self.find(name)?)));
        let (name, family) = match found {
            Some((name, family)) => (name, Some(family)),
            None => (USUAL, self.find(USUAL)),
        };
        // SAFETY: all texts live until the end, and all structures are written completely.
        unsafe {
            let mut metrics = DWRITE_FONT_METRICS {
                designUnitsPerEm: 2048,
                ascent: 2210,
                descent: 514,
                ..Default::default()
            };
            if let Some(family) = family {
                family
                    .GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style)?
                    .GetMetrics(&mut metrics);
            }
            let unit = size / f32::from(metrics.designUnitsPerEm.max(1));
            let ascent = (f32::from(metrics.ascent) * unit).ceil();
            let height = ascent
                + (f32::from(metrics.descent) * unit).ceil()
                + (f32::from(metrics.lineGap.max(0)) * unit).ceil();
            let height = height.max(1.0);

            let format = self.write.CreateTextFormat(
                name,
                &self.fonts,
                weight,
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                size.max(1.0),
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            // Letters from other fonts must not move the lines.
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, ascent)?;
            let units: Vec<u16> = text.encode_utf16().collect();
            let layout = self.write.CreateTextLayout(&units, &format, 0.0, 0.0)?;
            let mut measured = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut measured)?;
            // How far the ink reaches out of the layout, which has no width here.
            let ink = layout.GetOverhangMetrics()?;
            let usable = |value: f32| if value.is_finite() { value } else { 0.0 };
            // No font needs more, so a broken one can't ask for it.
            let left = usable(ink.left).clamp(0.0, size).ceil();
            let right = usable(ink.right).min(measured.widthIncludingTrailingWhitespace + size);
            let width = measured.widthIncludingTrailingWhitespace.max(right);
            Ok(Layout {
                layout,
                height,
                lines: text.split('\n').count(),
                left,
                width: left + width,
            })
        }
    }

    fn draw(&self, layout: &Layout, [r, g, b]: Color, canvas: &Canvas) -> Result<()> {
        let how = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let whole = RECT {
            left: 0,
            top: 0,
            right: canvas.width,
            bottom: canvas.height,
        };
        let channel = |value: u8| f32::from(value) / 255.0;
        let color = D2D1_COLOR_F {
            r: channel(r),
            g: channel(g),
            b: channel(b),
            a: 1.0,
        };
        // SAFETY: the canvas lives longer than the target.
        unsafe {
            let target = self.draw.CreateDCRenderTarget(&how)?;
            target.BindDC(canvas.dc, &whole)?;
            target.BeginDraw();
            target.Clear(Some(&D2D1_COLOR_F::default()));
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&color, None)?;
            let at = Vector2 {
                X: layout.left,
                Y: 0.0,
            };
            let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            target.DrawTextLayout(at, &layout.layout, &brush, options);
            target.EndDraw(None, None)
        }
    }
}

/// The names of all installed fonts that can be chosen, sorted.
pub fn families() -> Vec<String> {
    let names = with_tools(|tools| {
        // SAFETY: every buffer is as long as it says.
        unsafe {
            let count = tools.fonts.GetFontFamilyCount();
            let names = (0..count).filter_map(|at| {
                let names = tools.fonts.GetFontFamily(at).ok()?.GetFamilyNames().ok()?;
                let (mut index, mut exists) = (0, BOOL(0));
                let _ = names.FindLocaleName(w!("en-us"), &mut index, &mut exists);
                let index = if exists.as_bool() { index } else { 0 };
                let mut name = vec![0; names.GetStringLength(index).ok()? as usize + 1];
                names.GetString(index, &mut name).ok()?;
                name.pop();
                String::from_utf16(&name).ok()
            });
            Ok(names.collect::<Vec<_>>())
        }
    });
    let mut names = names.unwrap_or_default();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

/// Whether the family can be bold, and italic. Windows makes what a family does not have.
pub fn styles(_: &Font) -> (bool, bool) {
    (true, true)
}

impl TextEngine for SystemText {
    fn measure(&self, text: &str, size: f32, font: &Font) -> (f32, f32) {
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font)?;
            let width = (layout.width + size * 0.1).ceil();
            Ok((width, layout.height * layout.lines as f32))
        })
        .unwrap_or_default()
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
        let empty = || vec![0u8; width as usize * height as usize * 4];
        let Some(mut canvas) = Canvas::new(width as i32, height as i32) else {
            return empty();
        };
        let drawn = with_tools(|tools| {
            let layout = tools.lay_out(text, size, font)?;
            tools.draw(&layout, color, &canvas)
        });
        if drawn.is_none() {
            return empty();
        }
        let pixels = canvas.bytes().as_chunks::<4>().0;
        let pixels = pixels.iter().flat_map(|[b, g, r, a]| [*r, *g, *b, *a]);
        pixels.collect()
    }
}

impl SystemText {
    /// Where the cursor goes for a byte position in the text.
    pub fn caret(&self, text: &str, size: f32, font: &Font, at: usize) -> Caret {
        let units = text[..at].encode_utf16().count() as u32;
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font)?;
            let (mut x, mut y) = (0.0, 0.0);
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            // SAFETY: everything is written completely.
            unsafe {
                layout
                    .layout
                    .HitTestTextPosition(units, false, &mut x, &mut y, &mut hit)?;
            }
            // Counted, because the measured place of a line can lie between two pixels.
            let line = text[..at].matches('\n').count();
            Ok(Caret {
                x: layout.left + x,
                y: layout.height * line as f32,
                height: layout.height,
            })
        })
        .unwrap_or(Caret {
            x: 0.0,
            y: 0.0,
            height: size,
        })
    }

    /// The byte position closest to a point.
    pub fn position_at(&self, text: &str, size: f32, font: &Font, x: f32, y: f32) -> usize {
        let units = with_tools(|tools| {
            let layout = tools.lay_out(text, size, font)?;
            let last = layout.height * layout.lines as f32 - 1.0;
            let (mut after, mut inside) = (BOOL(0), BOOL(0));
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            // SAFETY: as above.
            unsafe {
                layout.layout.HitTestPoint(
                    x - layout.left,
                    y.clamp(0.0, last.max(0.0)),
                    &mut after,
                    &mut inside,
                    &mut hit,
                )?;
            }
            // Behind the letter if the point is in its second half.
            let more = if after.as_bool() { hit.length } else { 0 };
            Ok((hit.textPosition + more) as usize)
        });
        let mut left = units.unwrap_or(0);
        for (index, letter) in text.char_indices() {
            if left == 0 {
                return index;
            }
            left = left.saturating_sub(letter.len_utf16());
        }
        text.len()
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
        assert!(names.iter().any(|name| name == "Consolas"));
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
            font(Some("Consolas"), false, false),
            font(Some("Consolas"), true, false),
            font(Some("Consolas"), false, true),
            font(Some("Consolas"), true, true),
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
