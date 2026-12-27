//! Draws and measures text with cosmic-text, which GPUI uses too.

use std::{cell::RefCell, process::Command, sync::LazyLock};

use cosmic_text::{
    Attrs, Buffer, Cursor, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, Wrap,
};

use crate::core::{
    document::{Color, Font},
    render::TextEngine,
};

pub struct SystemText;

/// The name of the font that the desktop uses for this.
fn usual_font(kind: &str) -> Option<String> {
    let output = Command::new("fc-match")
        .args(["-f", "%{family[0]}", kind])
        .output()
        .ok()?;
    let name = String::from_utf8(output.stdout).ok()?;
    (!name.is_empty()).then_some(name)
}

/// The font of the windows.
pub fn usual() -> &'static str {
    static NAME: LazyLock<String> =
        LazyLock::new(|| usual_font("sans-serif").unwrap_or_else(|| "DejaVu Sans".into()));
    &NAME
}

/// A font for commands, in which all letters are equally wide.
pub fn fixed_width() -> &'static str {
    static NAME: LazyLock<String> =
        LazyLock::new(|| usual_font("monospace").unwrap_or_else(|| "DejaVu Sans Mono".into()));
    &NAME
}

/// The cursor: its left end and its top, and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub x: f32,
    pub y: f32,
    pub height: f32,
}

struct Tools {
    fonts: FontSystem,
    images: SwashCache,
    /// What is used if nothing or something unknown was chosen.
    usual: String,
}

thread_local! {
    static TOOLS: RefCell<Option<Tools>> = const { RefCell::new(None) };
}

fn with_tools<R>(run: impl FnOnce(&mut Tools) -> R) -> R {
    TOOLS.with_borrow_mut(|tools| run(tools.get_or_insert_with(Tools::new)))
}

struct Layout {
    lines: Vec<Buffer>,
    height: f32,
    ascent: f32,
    /// Room for letters that start left of where they should, as in handwriting.
    left: f32,
    /// How far the letters reach, with that room.
    width: f32,
}

impl Tools {
    fn new() -> Self {
        let fonts = FontSystem::new();
        let others = [
            "Noto Sans",
            "Ubuntu Sans",
            "Ubuntu",
            "Cantarell",
            "DejaVu Sans",
            "Liberation Sans",
        ];
        let usual = std::iter::once(usual())
            .chain(others)
            .find(|name| has(&fonts, name));
        let any = || {
            let face = fonts.db().faces().next()?;
            Some(face.families.first()?.0.clone())
        };
        let usual = usual.map(str::to_owned).or_else(any).unwrap_or_default();
        Self {
            fonts,
            images: SwashCache::new(),
            usual,
        }
    }

    fn lay_out(&mut self, text: &str, size: f32, font: &Font) -> Layout {
        let size = size.max(1.0);
        let chosen = font.family.as_deref().filter(|name| has(&self.fonts, name));
        let family = chosen.unwrap_or(&self.usual).to_owned();
        let look = Attrs::new()
            .family(Family::Name(&family))
            .weight(match font.is_bold {
                true => Weight::BOLD,
                false => Weight::NORMAL,
            })
            .style(match font.is_italic {
                true => Style::Italic,
                false => Style::Normal,
            });

        // Letters from other fonts must not move the lines, so only the chosen font counts.
        let (mut ascent, mut descent, mut gap) = (0.93 * size, 0.24 * size, 0.0);
        let query = cosmic_text::fontdb::Query {
            families: &[Family::Name(&family)],
            weight: look.weight,
            stretch: look.stretch,
            style: look.style,
        };
        if let Some(id) = self.fonts.db().query(&query)
            && let Some(face) = self.fonts.get_font(id, look.weight)
        {
            let metrics = face.as_swash().metrics(&[]).scale(size);
            (ascent, descent, gap) = (metrics.ascent, metrics.descent, metrics.leading.max(0.0));
        }
        let ascent = ascent.ceil();
        let height = (ascent + descent.ceil() + gap.ceil()).max(1.0);

        let mut layout = Layout {
            lines: Vec::new(),
            height,
            ascent,
            left: 0.0,
            width: 0.0,
        };
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for line in text.split('\n') {
            let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, height));
            buffer.set_wrap(Wrap::None);
            buffer.set_text(line, &look, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
            for run in buffer.layout_runs() {
                right = right.max(run.line_w);
                for glyph in run.glyphs {
                    let place = glyph.physical((0.0, 0.0), 1.0);
                    let image = self.images.get_image(&mut self.fonts, place.cache_key);
                    if let Some(image) = image.as_ref().filter(|image| image.placement.width > 0) {
                        let start = (place.x + image.placement.left) as f32;
                        left = left.min(start);
                        right = right.max(start + image.placement.width as f32);
                    }
                }
            }
            layout.lines.push(buffer);
        }
        // No font needs more, so a broken one can't ask for it.
        layout.left = (-left).clamp(0.0, size).ceil();
        layout.width = layout.left + right;
        layout
    }
}

fn has(fonts: &FontSystem, name: &str) -> bool {
    let mut names = fonts.db().faces().flat_map(|face| &face.families);
    names.any(|(known, _)| known == name)
}

/// The names of all installed fonts that can be chosen, sorted.
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = with_tools(|tools| {
        let faces = tools.fonts.db().faces();
        let names = faces.filter_map(|face| face.families.first());
        names.map(|(name, _)| name.clone()).collect()
    });
    names.retain(|name| !name.starts_with('.'));
    names.sort_by_cached_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// Whether the family can be bold, and italic. Letters can be made to lean, but not bolder.
pub fn styles(font: &Font) -> (bool, bool) {
    let is_bold = with_tools(|tools| {
        let chosen = font.family.as_deref();
        let family = chosen.filter(|name| has(&tools.fonts, name));
        let family = family.unwrap_or(&tools.usual);
        let faces: Vec<_> = tools
            .fonts
            .db()
            .faces()
            .filter(|face| face.families.iter().any(|(name, _)| name == family))
            .map(|face| (face.id, face.weight))
            .collect();
        faces.into_iter().any(|(id, weight)| {
            weight >= Weight::SEMIBOLD
                || tools.fonts.get_font(id, weight).is_some_and(|face| {
                    let mut kinds = face.as_swash().variations();
                    kinds.any(|kind| kind.tag() == u32::from_be_bytes(*b"wght"))
                })
        })
    });
    (is_bold, true)
}

impl TextEngine for SystemText {
    fn measure(&self, text: &str, size: f32, font: &Font) -> (f32, f32) {
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font);
            let width = (layout.width + size * 0.1).ceil();
            (width, layout.height * layout.lines.len() as f32)
        })
    }

    fn draw(
        &self,
        text: &str,
        size: f32,
        font: &Font,
        [r, g, b]: Color,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font);
            let color = cosmic_text::Color::rgb(r, g, b);
            for (at, line) in layout.lines.iter().enumerate() {
                let y = layout.height * at as f32 + layout.ascent;
                for glyph in line.layout_runs().flat_map(|run| run.glyphs) {
                    let place = glyph.physical((layout.left, y), 1.0);
                    let draw = |dx: i32, dy: i32, ink: cosmic_text::Color| {
                        let (x, y) = (place.x + dx, place.y + dy);
                        let is_inside = (0..width as i32).contains(&x)
                            && (0..height as i32).contains(&y)
                            && ink.a() > 0;
                        if is_inside {
                            let at = (y as usize * width as usize + x as usize) * 4;
                            lay_over(&mut pixels[at..at + 4], ink.as_rgba());
                        }
                    };
                    tools
                        .images
                        .with_pixels(&mut tools.fonts, place.cache_key, color, draw);
                }
            }
        });
        pixels
    }
}

/// `under` has its opacity multiplied in, `over` has not.
fn lay_over(under: &mut [u8], over: [u8; 4]) {
    let alpha = u32::from(over[3]);
    let part = |value: u8, of: u32| (u32::from(value) * of + 127) / 255;
    for (channel, under) in under.iter_mut().enumerate() {
        let over = match channel {
            3 => alpha,
            _ => part(over[channel], alpha),
        };
        *under = (over + part(*under, 255 - alpha)).min(255) as u8;
    }
}

impl SystemText {
    /// Where the cursor goes for a byte position in the text.
    pub fn caret(&self, text: &str, size: f32, font: &Font, at: usize) -> Caret {
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font);
            let line = text[..at].matches('\n').count();
            let start = text[..at].rfind('\n').map_or(0, |at| at + 1);
            let cursor = Cursor::new(0, at - start);
            let place = layout.lines[line].cursor_position(&cursor);
            Caret {
                x: layout.left + place.map_or(0.0, |(x, _)| x),
                y: layout.height * line as f32,
                height: layout.height,
            }
        })
    }

    /// The byte position closest to a point.
    pub fn position_at(&self, text: &str, size: f32, font: &Font, x: f32, y: f32) -> usize {
        with_tools(|tools| {
            let layout = tools.lay_out(text, size, font);
            let last = layout.lines.len() - 1;
            // `as` limits values that do not fit.
            let line = ((y / layout.height).floor().max(0.0) as usize).min(last);
            let before: usize = text.split('\n').take(line).map(|line| line.len() + 1).sum();
            let hit = layout.lines[line].hit(x - layout.left, layout.height / 2.0);
            before + hit.map_or(0, |cursor| cursor.index)
        })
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
        assert!(names.iter().any(|name| name == "DejaVu Sans Mono"));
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
            font(Some("DejaVu Sans Mono"), false, false),
            font(Some("DejaVu Sans Mono"), true, false),
            font(Some("DejaVu Sans Mono"), false, true),
            font(Some("DejaVu Sans Mono"), true, true),
            font(Some("DejaVu Serif"), false, false),
        ];
        let all: Vec<_> = looks.iter().map(drawn).collect();
        for (n, one) in all.iter().enumerate() {
            assert!(!all[..n].contains(one), "{:?} looks like another", looks[n]);
        }
        // In a font where all letters are equally wide, they are.
        let mono = &looks[4];
        let place = |at| SystemText.caret("iiMM", 30.0, mono, at).x;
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
