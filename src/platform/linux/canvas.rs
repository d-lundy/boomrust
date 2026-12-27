//! Draws into plain memory, for the windows that work without GPUI.
//!
//! Every pixel is a number, `0xffRRGGBB`. In memory that is the order blue, green, red, which X11
//! and Wayland both use.

use std::{path::PathBuf, process::Command};

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap, fontdb,
};
use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, PixmapRef,
    PremultipliedColorU8, Rect, Stroke, Transform,
};

use crate::core::{
    document::Color,
    geometry::Area,
    picture::{Picture, byte_size},
    selection::PixelRect,
};

pub const WHITE: Color = [255; 3];

const SOLID: u32 = 0xff00_0000;

fn number([r, g, b]: Color) -> u32 {
    SOLID | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

/// A picture that is shown or was captured. It never has clear parts.
#[derive(Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let count = byte_size(width, height)? / 4;
        Ok(Self {
            width: width as i32,
            height: height as i32,
            pixels: vec![SOLID; count],
        })
    }

    /// Shows clear parts on white.
    pub fn of(picture: &Picture) -> Self {
        let (width, height) = picture.size();
        let pixels = picture.rgba().as_chunks::<4>().0.iter();
        let pixels = pixels.map(|[r, g, b, a]| {
            let a = u32::from(*a);
            number([*r, *g, *b].map(|c| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8))
        });
        Self {
            width: width as i32,
            height: height as i32,
            pixels: pixels.collect(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub fn area(&self) -> Area {
        Area::new(0, 0, self.width, self.height)
    }

    pub fn row(&self, y: i32) -> &[u32] {
        let start = y as usize * self.width as usize;
        &self.pixels[start..start + self.width as usize]
    }

    pub fn frame(&mut self) -> Frame<'_> {
        Frame {
            width: self.width,
            height: self.height,
            pixels: &mut self.pixels,
        }
    }

    /// The same picture in another size, with smooth edges.
    pub fn scaled(&self, (width, height): (u32, u32)) -> Option<Self> {
        // The channels are treated alike, so their order does not matter.
        let bytes: Vec<u8> = self.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        let from = PixmapRef::from_bytes(&bytes, self.width as u32, self.height as u32)?;
        let mut to = Pixmap::new(width, height)?;
        let how = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        let scale = Transform::from_scale(
            width as f32 / self.width as f32,
            height as f32 / self.height as f32,
        );
        to.draw_pixmap(0, 0, from, &how, scale, None);
        let pixels = to.data().as_chunks::<4>().0.iter();
        Some(Self {
            width: width as i32,
            height: height as i32,
            pixels: pixels.map(|p| u32::from_le_bytes(*p) | SOLID).collect(),
        })
    }

    pub fn color(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width as u32 || y >= self.height as u32 {
            return None;
        }
        let [b, g, r, _] = self.row(y as i32)[x as usize].to_le_bytes();
        Some([r, g, b])
    }

    pub fn part(&self, area: PixelRect) -> Result<Picture, String> {
        if !area.is_inside(self.size()) {
            return Err("The area is outside the picture.".into());
        }
        let mut rgba = Vec::with_capacity(byte_size(area.width, area.height)?);
        for y in area.y..area.y + area.height {
            let row = &self.row(y as i32)[area.x as usize..(area.x + area.width) as usize];
            for pixel in row {
                let [b, g, r, _] = pixel.to_le_bytes();
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Picture::new(area.width, area.height, rgba)
    }
}

/// Turns pixels as the screen has them into 8 bits for each color.
pub fn convert(from: &[u32], to: &mut [u32], masks: [u32; 3]) {
    if masks == [0x00ff_0000, 0xff00, 0xff] {
        for (to, from) in to.iter_mut().zip(from) {
            *to = from | 0xff00_0000;
        }
        return;
    }
    let parts = masks.map(|mask| (mask, mask.trailing_zeros(), mask.count_ones()));
    for (to, from) in to.iter_mut().zip(from) {
        let [r, g, b] = parts.map(|(mask, shift, bits)| {
            let most = (1u64 << bits) - 1;
            let value = u64::from((from & mask).checked_shr(shift).unwrap_or(0));
            ((value * 255 + most / 2) / most.max(1)) as u32
        });
        *to = 0xff00_0000 | r << 16 | g << 8 | b;
    }
}

/// Memory that is about to be shown.
pub struct Frame<'a> {
    pub width: i32,
    pub height: i32,
    pub pixels: &'a mut [u32],
}

/// `under` with as much of `over` as `alpha` says, out of 255.
fn mix(under: u32, over: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| {
        let (u, o) = (under >> shift & 255, over >> shift & 255);
        ((o * alpha + u * (255 - alpha) + 127) / 255) << shift
    };
    SOLID | channel(16) | channel(8) | channel(0)
}

impl Frame<'_> {
    pub fn area(&self) -> Area {
        Area::new(0, 0, self.width, self.height)
    }

    fn row(&mut self, y: i32, from: i32, to: i32) -> &mut [u32] {
        let start = y as usize * self.width as usize;
        &mut self.pixels[start + from as usize..start + to as usize]
    }

    fn for_rows(&mut self, area: Area, mut change: impl FnMut(i32, &mut [u32])) {
        let area = area.intersect(self.area());
        if !area.is_empty() {
            for y in area.top..area.bottom {
                change(y, self.row(y, area.left, area.right));
            }
        }
    }

    /// Shows the same area of a picture of the same size.
    pub fn copy(&mut self, from: &Canvas, area: Area) {
        let area = area.intersect(from.area());
        self.for_rows(area, |y, row| {
            row.copy_from_slice(&from.row(y)[area.left as usize..area.right as usize]);
        });
    }

    /// The same, but darker. `light` is what is left of it, out of 256.
    pub fn copy_dimmed(&mut self, from: &Canvas, area: Area, light: u32) {
        let area = area.intersect(from.area());
        self.for_rows(area, |y, row| {
            let from = &from.row(y)[area.left as usize..area.right as usize];
            for (to, from) in row.iter_mut().zip(from) {
                let red_blue = (((from & 0x00ff_00ff) * light) >> 8) & 0x00ff_00ff;
                let green = (((from & 0x0000_ff00) * light) >> 8) & 0x0000_ff00;
                *to = SOLID | red_blue | green;
            }
        });
    }

    pub fn fill(&mut self, area: Area, color: Color) {
        self.for_rows(area, |_, row| row.fill(number(color)));
    }

    /// Lays a color over the area.
    pub fn tint(&mut self, area: Area, color: Color, opacity: f32) {
        let alpha = (opacity * 255.0).round() as u32;
        self.for_rows(area, |_, row| {
            for pixel in row {
                *pixel = mix(*pixel, number(color), alpha);
            }
        });
    }

    /// Draws a border inside the edges of `area`.
    pub fn border(&mut self, area: Area, line: i32, color: Color, clip: Area) {
        let Area {
            left,
            top,
            right,
            bottom,
        } = area;
        for side in [
            Area::new(left, top, right, top + line),
            Area::new(left, bottom - line, right, bottom),
            Area::new(left, top, left + line, bottom),
            Area::new(right - line, top, right, bottom),
        ] {
            self.fill(side.intersect(clip), color);
        }
    }

    /// Shows a part of a picture larger or smaller, without mixing pixels.
    pub fn enlarge(&mut self, from: &Canvas, part: Area, to: Area, clip: Area) {
        let part_size = (i64::from(part.width()), i64::from(part.height()));
        let to_size = (i64::from(to.width()), i64::from(to.height()));
        let seen = to.intersect(clip);
        self.for_rows(seen, |y, row| {
            let from_y = part.top + (i64::from(y - to.top) * part_size.1 / to_size.1) as i32;
            if !(0..from.height).contains(&from_y) {
                return;
            }
            let from = from.row(from_y);
            for (x, pixel) in (seen.left..).zip(row) {
                let from_x = part.left + (i64::from(x - to.left) * part_size.0 / to_size.0) as i32;
                if let Some(color) = usize::try_from(from_x).ok().and_then(|x| from.get(x)) {
                    *pixel = *color;
                }
            }
        });
    }

    pub fn lay_over(&mut self, layer: &Layer, (left, top): (i32, i32), clip: Area) {
        let (width, height) = (layer.0.width() as i32, layer.0.height() as i32);
        let area = Area::new(left, top, left + width, top + height).intersect(clip);
        let pixels = layer.0.pixels();
        self.for_rows(area, |y, row| {
            let start = ((y - top) * width + (area.left.max(0) - left)) as usize;
            for (under, over) in row.iter_mut().zip(&pixels[start..]) {
                if over.alpha() == 0 {
                    continue;
                }
                let clear = 255 - u32::from(over.alpha());
                let channel = |shift: u32, over: u8| {
                    let under = *under >> shift & 255;
                    (u32::from(over) + (under * clear + 127) / 255).min(255) << shift
                };
                *under = SOLID
                    | channel(16, over.red())
                    | channel(8, over.green())
                    | channel(0, over.blue());
            }
        });
    }
}

/// How a rounded rectangle looks.
#[derive(Clone, Copy)]
pub struct Shape {
    pub corner: f32,
    pub fill: (Color, f32),
    /// The width and color of a line along the inside of its edge.
    pub line: Option<(f32, Color)>,
}

/// A small picture with clear parts.
pub struct Layer(Pixmap);

impl Layer {
    pub fn shape(width: u32, height: u32, look: Shape) -> Option<Self> {
        let mut pixmap = Pixmap::new(width, height)?;
        let (width, height) = (width as f32, height as f32);
        let paint = |[r, g, b]: Color, opacity: f32| {
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, (opacity * 255.0).round() as u8);
            paint
        };
        let inset = look.line.map_or(0.0, |(line, _)| line / 2.0);
        let path = rounded(width, height, look.corner, inset)?;
        let (color, opacity) = look.fill;
        pixmap.fill_path(
            &path,
            &paint(color, opacity),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        if let Some((line, color)) = look.line {
            let stroke = Stroke {
                width: line,
                ..Stroke::default()
            };
            pixmap.stroke_path(
                &path,
                &paint(color, 1.0),
                &stroke,
                Transform::identity(),
                None,
            );
        }
        Some(Self(pixmap))
    }

    /// One of the icons in `ui::icons`, which are black.
    pub fn icon(svg: &str, side: u32, [r, g, b]: Color) -> Option<Self> {
        let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
        let mut pixmap = Pixmap::new(side, side)?;
        let scale = side as f32 / tree.size().width();
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        for pixel in pixmap.pixels_mut() {
            let alpha = pixel.alpha();
            let part = |c: u8| ((u16::from(c) * u16::from(alpha) + 127) / 255) as u8;
            *pixel = PremultipliedColorU8::from_rgba(part(r), part(g), part(b), alpha)
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
        Some(Self(pixmap))
    }

    pub fn size(&self) -> (i32, i32) {
        (self.0.width() as i32, self.0.height() as i32)
    }

    /// For the icon in the tray: opacity, red, green, blue.
    pub fn argb(&self) -> Vec<u8> {
        let pixels = self.0.pixels().iter().map(|pixel| pixel.demultiply());
        pixels
            .flat_map(|c| [c.alpha(), c.red(), c.green(), c.blue()])
            .collect()
    }

    /// Red, green, blue, opacity, with the opacity multiplied in.
    pub fn pixels(&self) -> &[PremultipliedColorU8] {
        self.0.pixels()
    }
}

fn rounded(width: f32, height: f32, corner: f32, inset: f32) -> Option<tiny_skia::Path> {
    let rect = Rect::from_ltrb(inset, inset, width - inset, height - inset)?;
    let r = (corner - inset)
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0);
    if r <= 0.0 {
        return Some(PathBuilder::from_rect(rect));
    }
    // How far the handles of a curve are from its ends, to look like a part of a circle.
    let h = r * 0.447_715;
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let mut path = PathBuilder::new();
    path.move_to(left + r, top);
    path.line_to(right - r, top);
    path.cubic_to(right - h, top, right, top + h, right, top + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - h, right - h, bottom, right - r, bottom);
    path.line_to(left + r, bottom);
    path.cubic_to(left + h, bottom, left, bottom - h, left, bottom - r);
    path.line_to(left, top + r);
    path.cubic_to(left, top + h, left + h, top, left + r, top);
    path.close();
    path.finish()
}

/// The letters of the desktop. Only the files that are needed are read, because reading all
/// installed fonts takes longer than a whole capture.
pub struct Letters {
    system: FontSystem,
    cache: SwashCache,
    family: String,
}

impl Default for Letters {
    fn default() -> Self {
        Self::new()
    }
}

impl Letters {
    pub fn new() -> Self {
        let mut fonts = fontdb::Database::new();
        for file in usual_files() {
            // A broken file only means that another font is used.
            let _ = fonts.load_font_file(file);
        }
        let system = if fonts.is_empty() {
            FontSystem::new()
        } else {
            FontSystem::new_with_locale_and_db("en-US".into(), fonts)
        };
        let first = system.db().faces().next();
        let family = first.and_then(|face| face.families.first());
        let family = family.map(|(name, _)| name.clone()).unwrap_or_default();
        Self {
            system,
            cache: SwashCache::new(),
            family,
        }
    }

    fn lay_out(&mut self, text: &str, size: f32, is_bold: bool) -> Buffer {
        let size = size.max(1.0);
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, size * 1.3));
        buffer.set_wrap(Wrap::None);
        let weight = if is_bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        };
        let look = Attrs::new()
            .family(Family::Name(&self.family))
            .weight(weight);
        buffer.set_text(text, &look, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        buffer
    }

    pub fn measure(&mut self, text: &str, size: f32, is_bold: bool) -> i32 {
        let buffer = self.lay_out(text, size, is_bold);
        let widths = buffer.layout_runs().map(|run| run.line_w);
        widths.fold(0.0, f32::max).ceil() as i32
    }

    /// Writes one line in the middle of `area`.
    pub fn write(
        &mut self,
        frame: &mut Frame,
        area: Area,
        text: &str,
        (size, is_bold): (f32, bool),
        color: Color,
        clip: Area,
    ) {
        let buffer = self.lay_out(text, size, is_bold);
        let clip = clip.intersect(area).intersect(frame.area());
        let Some(run) = buffer.layout_runs().next() else {
            return;
        };
        let x = area.left as f32 + (area.width() as f32 - run.line_w) / 2.0;
        // Capital letters are about 0.72 high, and look best with the same space above and below.
        let y = area.top as f32 + (area.height() as f32 + size * 0.72) / 2.0;
        let base = cosmic_text::Color::rgb(color[0], color[1], color[2]);
        for glyph in run.glyphs {
            let place = glyph.physical((x.round(), y.round()), 1.0);
            let draw = |dx: i32, dy: i32, ink: cosmic_text::Color| {
                let (x, y) = (place.x + dx, place.y + dy);
                let is_inside =
                    (clip.left..clip.right).contains(&x) && (clip.top..clip.bottom).contains(&y);
                if is_inside {
                    let pixel = &mut frame.pixels[(y * frame.width + x) as usize];
                    *pixel = mix(*pixel, number([ink.r(), ink.g(), ink.b()]), ink.a().into());
                }
            };
            self.cache
                .with_pixels(&mut self.system, place.cache_key, base, draw);
        }
    }
}

/// Asks fontconfig, which every desktop has.
fn usual_files() -> Vec<PathBuf> {
    let find = |what: &str| {
        let output = Command::new("fc-match")
            .args(["-f", "%{file}", what])
            .output()
            .ok()?;
        let path = PathBuf::from(String::from_utf8(output.stdout).ok()?);
        path.is_file().then_some(path)
    };
    let mut files: Vec<_> = ["sans-serif", "sans-serif:bold"]
        .into_iter()
        .filter_map(find)
        .collect();
    files.dedup();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_parts_stay_exact() {
        let rgba: Vec<u8> = (0..6 * 4u8)
            .flat_map(|n| [n, 100 + n, 200 - n, 255])
            .collect();
        let picture = Picture::new(6, 4, rgba).unwrap();
        let canvas = Canvas::of(&picture);
        assert_eq!(canvas.part(PixelRect::whole((6, 4))), Ok(picture));
        assert_eq!(canvas.color(1, 2), Some([13, 113, 187]));
        assert_eq!(canvas.color(6, 0), None);
        let outside = PixelRect {
            x: 5,
            y: 0,
            width: 2,
            height: 1,
        };
        assert!(canvas.part(outside).is_err());
    }

    #[test]
    fn drawing_stays_inside_the_clip_and_the_frame() {
        let mut canvas = Canvas::new(40, 30).unwrap();
        let look = Shape {
            corner: 6.0,
            fill: ([255, 0, 0], 1.0),
            line: Some((2.0, [0, 255, 0])),
        };
        let layer = Layer::shape(30, 20, look).unwrap();
        let clip = Area::new(10, 0, 20, 30);
        let mut letters = Letters::new();
        let mut frame = canvas.frame();
        // Reaches out on every side.
        for at in [(-10, -10), (25, 20), (5, 5)] {
            frame.lay_over(&layer, at, clip);
        }
        let area = Area::new(-20, -5, 80, 40);
        letters.write(&mut frame, area, "WWWW", (30.0, true), WHITE, clip);
        frame.border(area, 8, WHITE, clip);
        frame.tint(area, WHITE, 0.5);
        for y in 0..30 {
            assert_ne!(canvas.row(y)[12], SOLID);
        }
        let mut canvas = Canvas::new(40, 30).unwrap();
        canvas.frame().lay_over(&layer, (5, 5), clip);
        assert_eq!(canvas.color(15, 15), Some([255, 0, 0]));
        assert_eq!(canvas.color(15, 5), Some([0, 255, 0]));
        assert_eq!(canvas.color(9, 15), Some([0; 3]));
        assert_eq!(canvas.color(20, 15), Some([0; 3]));
    }

    #[test]
    fn letters_and_icons_leave_ink() {
        let mut letters = Letters::new();
        let width = letters.measure("Copy", 20.0, true);
        assert!((30..80).contains(&width), "{width}");
        let mut canvas = Canvas::new(100, 40).unwrap();
        let area = canvas.area();
        let mut frame = canvas.frame();
        letters.write(&mut frame, area, "Copy", (20.0, true), WHITE, area);
        let ink = canvas.pixels.iter().filter(|p| **p == 0xffff_ffff).count();
        assert!(ink > 40, "{ink}");
        let icon = Layer::icon(crate::ui::icons::PIN, 24, [255, 0, 0]).unwrap();
        assert!(
            icon.pixels()
                .iter()
                .any(|p| p.alpha() > 250 && p.red() > 250)
        );
    }

    #[test]
    fn colors_with_ten_bits_become_eight() {
        let masks = [0x3ff << 20, 0x3ff << 10, 0x3ff];
        let mut to = [0; 2];
        convert(&[1023 << 20 | 512 << 10, 0xffff_ffff], &mut to, masks);
        assert_eq!(to, [0xffff_8000, 0xffff_ffff]);
        convert(&[0x0012_3456], &mut to, [0x00ff_0000, 0xff00, 0xff]);
        assert_eq!(to[0], 0xff12_3456);
    }
}
