//! Pictures in memory that GDI can draw on, and small shapes with soft edges.

use std::{
    mem::ManuallyDrop,
    sync::{Mutex, PoisonError},
    thread::Builder,
};

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows::{
    Win32::{
        Foundation::{COLORREF, POINT, RECT, SIZE},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, AlphaBlend, BI_RGB, BITMAPINFO,
            BITMAPINFOHEADER, BLENDFUNCTION, BitBlt, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
            CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX,
            DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
            GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, SRCCOPY,
            SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::core::picture::Picture;

/// What the system uses for its own text.
pub const LETTERS: PCWSTR = w!("Segoe UI");
/// The system's signs. Windows 10 and 11 both have this font.
pub const SIGNS: PCWSTR = w!("Segoe MDL2 Assets");

pub fn rgb([r, g, b]: [u8; 3]) -> COLORREF {
    COLORREF(u32::from_le_bytes([r, g, b, 0]))
}

/// A picture in memory: blue, green, red and opacity, from the top down.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // From the top down.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the header is complete. `Drop` frees both objects.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            let before = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                before,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    /// With the opacity as it is. For `AlphaBlend`, it has to be multiplied in.
    pub fn of(picture: &Picture) -> Option<Self> {
        let (width, height) = picture.size();
        let mut canvas = Self::new(width as i32, height as i32)?;
        let from = picture.rgba().as_chunks::<4>().0;
        let to = canvas.bytes().as_chunks_mut::<4>().0;
        for (to, [r, g, b, a]) in to.iter_mut().zip(from) {
            *to = [*b, *g, *r, *a];
        }
        Some(canvas)
    }

    /// The same picture for another thread, which must not free it.
    ///
    /// # Safety
    ///
    /// Only one of the two may be used at a time, and this one must stay until the other is gone.
    pub unsafe fn lend(&mut self) -> ManuallyDrop<Self> {
        ManuallyDrop::new(Self {
            dc: self.dc,
            bitmap: self.bitmap,
            before: self.before,
            bits: self.bits,
            width: self.width,
            height: self.height,
        })
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        let length = self.width as usize * self.height as usize * 4;
        // SAFETY: Windows made the picture with exactly this size. `GdiFlush` finishes what this
        // thread draws, and other threads do the same before they give the picture back.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, length)
        }
    }

    pub fn read(&self) -> &[u8] {
        let length = self.width as usize * self.height as usize * 4;
        // SAFETY: as in `bytes`.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, length)
        }
    }

    /// Windows gives memory only when it is used for the first time, page by page. This does it now.
    pub fn warm_up(&mut self) {
        for byte in self.bytes().iter_mut().step_by(4096) {
            // Else the compiler may leave it out.
            // SAFETY: a byte of this picture.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
    }

    /// Fills this with a darker copy of another picture that is as large, without opacity.
    pub fn dim(&mut self, from: &Self, opacity: f32) {
        assert_eq!((self.width, self.height), (from.width, from.height));
        let mix = mixer([0; 3], opacity);
        let row = self.width as usize;
        let from = from.read().as_chunks::<4>().0;
        in_parts(self.bytes().as_chunks_mut::<4>().0, row, |first, to| {
            for (to, from) in to.iter_mut().zip(&from[first..]) {
                *to = mix(*from);
            }
        });
    }

    /// Lays one color over an area, and takes the opacity away there.
    pub fn tint(&mut self, area: RECT, color: [u8; 3], opacity: f32) {
        let mix = mixer(color, opacity);
        let row = self.width as usize;
        let across = |x: i32| x.clamp(0, self.width) as usize;
        let down = |y: i32| y.clamp(0, self.height) as usize;
        let (left, right) = (across(area.left), across(area.right));
        let (top, bottom) = (down(area.top), down(area.bottom));
        if left >= right || top >= bottom {
            return;
        }
        let pixels = self.bytes().as_chunks_mut::<4>().0;
        in_parts(&mut pixels[top * row..bottom * row], row, |_, part| {
            for line in part.chunks_exact_mut(row) {
                for pixel in &mut line[left..right] {
                    *pixel = mix(*pixel);
                }
            }
        });
    }

    /// Copies a part of this to another place.
    pub fn copy_to(&self, to: HDC, at: RECT, from: (i32, i32)) {
        let (width, height) = (at.right - at.left, at.bottom - at.top);
        // SAFETY: both are valid, and GDI cuts off what is outside.
        let _ = unsafe {
            BitBlt(
                to,
                at.left,
                at.top,
                width,
                height,
                Some(self.dc),
                from.0,
                from.1,
                SRCCOPY,
            )
        };
    }

    /// Lays this over something else, with its opacity.
    pub fn lay_over(&self, to: HDC, (x, y): (i32, i32)) {
        blend(to, x, y, self.width, self.height, self, 255, true);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: `new` made both, and nothing uses them any more.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "as in GDI")]
fn blend(
    to: HDC,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    from: &Canvas,
    opacity: u8,
    own_opacity: bool,
) {
    let how = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: opacity,
        AlphaFormat: if own_opacity { AC_SRC_ALPHA as u8 } else { 0 },
    };
    // SAFETY: both are valid, and the whole source is used.
    let _ = unsafe {
        AlphaBlend(
            to,
            x,
            y,
            width,
            height,
            from.dc,
            0,
            0,
            from.width,
            from.height,
            how,
        )
    };
}

/// Lays one color over a pixel. `AlphaBlend` takes several times longer for a whole display.
fn mixer([r, g, b]: [u8; 3], opacity: f32) -> impl Fn([u8; 4]) -> [u8; 4] + Copy + Sync {
    let keep = ((1.0 - opacity) * 256.0).round() as u32;
    // 128 rounds. The most that can come out is 255 * 256 + 128, which fits into 16 bits.
    let add = |color: u8| u32::from(color) * (256 - keep) + 128;
    let (add_red_blue, add_green) = (add(r) << 16 | add(b), add(g));
    move |pixel| {
        let color = u32::from_le_bytes(pixel);
        let red_blue = (((color & 0xff_00ff) * keep + add_red_blue) >> 8) & 0xff_00ff;
        let green = (((color >> 8) & 0xff) * keep + add_green) & 0xff00;
        (red_blue | green).to_le_bytes()
    }
}

/// Does something with whole rows of pixels, on several threads if there are many. It says how
/// many pixels come before each part.
fn in_parts(pixels: &mut [[u8; 4]], row: usize, work: impl Fn(usize, &mut [[u8; 4]]) + Sync) {
    const ENOUGH: usize = 256 * 1024;
    if pixels.len() < ENOUGH {
        return work(0, pixels);
    }
    let part = (pixels.len() / row).div_ceil(4) * row;
    let parts = Mutex::new(pixels.chunks_mut(part).enumerate());
    let help = || {
        loop {
            let next = parts.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some((n, pixels)) = next else { break };
            work(n * part, pixels);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..4 {
            // Without more threads it only takes longer, because this one does what is left.
            let _ = thread().spawn_scoped(scope, help);
        }
        help();
    });
}

/// For new threads. Windows may refuse one, and that must not end the app.
pub fn thread() -> Builder {
    #[cfg(test)]
    if tests::REFUSED.get() {
        // More than Windows has for a whole process.
        return Builder::new().stack_size(1 << 50);
    }
    Builder::new()
}

/// A rectangle with round corners.
#[derive(Clone, Copy)]
pub struct Shape {
    pub corner: f32,
    /// Color and opacity.
    pub fill: ([u8; 3], f32),
    /// Its width, and its color.
    pub line: Option<(f32, [u8; 3])>,
}

pub fn shape(width: i32, height: i32, what: Shape) -> Option<Canvas> {
    let mut canvas = Canvas::new(width, height)?;
    let mut pixels = Pixmap::new(width as u32, height as u32)?;
    let path = |inset: f32| {
        let (left, top) = (inset, inset);
        let (right, bottom) = (width as f32 - inset, height as f32 - inset);
        let corner = (what.corner - inset)
            .min((right - left) / 2.0)
            .min((bottom - top) / 2.0)
            .max(0.0);
        // How far the control points of a quarter of a circle are from its ends.
        let k = corner * 0.447_715;
        let mut path = PathBuilder::new();
        path.move_to(left + corner, top);
        path.line_to(right - corner, top);
        path.cubic_to(right - k, top, right, top + k, right, top + corner);
        path.line_to(right, bottom - corner);
        path.cubic_to(right, bottom - k, right - k, bottom, right - corner, bottom);
        path.line_to(left + corner, bottom);
        path.cubic_to(left + k, bottom, left, bottom - k, left, bottom - corner);
        path.line_to(left, top + corner);
        path.cubic_to(left, top + k, left + k, top, left + corner, top);
        path.close();
        path.finish()
    };
    let paint = |[r, g, b]: [u8; 3], opacity: f32| {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, (opacity * 255.0).round() as u8);
        paint.anti_alias = true;
        paint
    };
    let (color, opacity) = what.fill;
    let whole = Transform::identity();
    pixels.fill_path(
        &path(0.0)?,
        &paint(color, opacity),
        FillRule::Winding,
        whole,
        None,
    );
    if let Some((width, color)) = what.line {
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        pixels.stroke_path(
            &path(width / 2.0)?,
            &paint(color, 1.0),
            &stroke,
            whole,
            None,
        );
    }
    let to = canvas.bytes().as_chunks_mut::<4>().0;
    for (to, [r, g, b, a]) in to.iter_mut().zip(pixels.data().as_chunks::<4>().0) {
        *to = [*b, *g, *r, *a];
    }
    Some(canvas)
}

/// A frame of whole pixels inside the edges of `area`.
pub fn frame(to: HDC, area: RECT, width: i32, color: [u8; 3]) {
    let RECT {
        left,
        top,
        right,
        bottom,
    } = area;
    let part = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    for side in [
        part(left, top, right, top + width),
        part(left, bottom - width, right, bottom),
        part(left, top + width, left + width, bottom - width),
        part(right - width, top + width, right, bottom - width),
    ] {
        fill(to, side, color);
    }
}

pub fn fill(to: HDC, area: RECT, color: [u8; 3]) {
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect};
    // SAFETY: the brush lives for the call only.
    unsafe {
        let brush = CreateSolidBrush(rgb(color));
        FillRect(to, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// A font of the system, in pixels.
pub struct Font(HFONT);

impl Font {
    pub fn new(name: PCWSTR, size: f64, weight: i32) -> Self {
        // SAFETY: the name is a constant. `Drop` frees the font.
        Self(unsafe {
            CreateFontW(
                -(size.round() as i32),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                name,
            )
        })
    }

    /// How wide and high one line is.
    pub fn measure(&self, text: &str) -> (i32, i32) {
        let mut size = SIZE::default();
        // SAFETY: everything lives until the end, and the font is taken out again.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, self.0.into());
            let text: Vec<u16> = text.encode_utf16().collect();
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            SelectObject(dc, before);
            let _ = DeleteDC(dc);
        }
        (size.cx, size.cy)
    }

    /// Writes one line in the middle of an area.
    pub fn write(&self, to: HDC, area: RECT, text: &str, color: [u8; 3]) {
        let mut text: Vec<u16> = HSTRING::from(text).to_vec();
        let mut area = area;
        // SAFETY: as above.
        unsafe {
            let before = SelectObject(to, self.0.into());
            SetBkMode(to, TRANSPARENT);
            SetTextColor(to, rgb(color));
            let how = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
            DrawTextW(to, &mut text, &mut area, how);
            SelectObject(to, before);
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: `new` made it.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// White letters over a shape, for a window that is see-through. GDI knows no opacity, so its
/// letters are drawn on black first.
pub fn write_over(shape: &mut Canvas, font: &Font, text: &str) -> Option<()> {
    let (width, height) = (shape.width, shape.height);
    let mut letters = Canvas::new(width, height)?;
    let area = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    font.write(letters.dc, area, text, [255; 3]);
    let from = letters.bytes().as_chunks::<4>().0;
    let to = shape.bytes().as_chunks_mut::<4>().0;
    for (to, from) in to.iter_mut().zip(from) {
        let cover = u32::from(from[1]);
        for channel in to {
            *channel = (cover + u32::from(*channel) * (255 - cover) / 255) as u8;
        }
    }
    Some(())
}

pub fn has(area: RECT, at: POINT) -> bool {
    (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// Whether Windows refuses the threads that this one starts.
        pub static REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[test]
    fn all_parts_are_done_without_more_threads() {
        for refused in [false, true] {
            REFUSED.set(refused);
            assert_eq!(thread().spawn(|| {}).is_err(), refused);
            let mut pixels = vec![[0; 4]; 1000 * 1027];
            in_parts(&mut pixels, 1000, |first, part| {
                for (n, pixel) in part.iter_mut().enumerate() {
                    assert_eq!(*pixel, [0; 4], "each only once");
                    *pixel = ((first + n + 1) as u32).to_le_bytes();
                }
            });
            let right = |(n, pixel): (usize, &[u8; 4])| *pixel == (n as u32 + 1).to_le_bytes();
            assert!(pixels.iter().enumerate().all(right));
        }
        REFUSED.set(false);
    }

    #[test]
    fn a_shape_has_round_corners_and_letters() {
        let look = Shape {
            corner: 8.0,
            fill: ([0; 3], 0.75),
            line: None,
        };
        let mut shape = shape(80, 40, look).unwrap();
        assert_eq!(shape.read()[..4], [0; 4], "the corner is empty");
        let middle = (20 * 80 + 2) * 4;
        assert_eq!(shape.read()[middle..middle + 4], [0, 0, 0, 191]);
        write_over(&mut shape, &Font::new(LETTERS, 24.0, 600), "HH").unwrap();
        assert!(
            shape
                .read()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 250)
        );
    }

    #[test]
    fn a_picture_comes_through_unchanged() {
        let picture = Picture::new(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 255]).unwrap();
        assert_eq!(
            Canvas::of(&picture).unwrap().read(),
            [3, 2, 1, 4, 7, 6, 5, 255]
        );
        assert!(Canvas::new(0, 5).is_none());
    }

    /// Every value a color can have, in pictures whose rows don't divide evenly between threads.
    fn colorful(width: i32, height: i32) -> Canvas {
        let mut canvas = Canvas::new(width, height).unwrap();
        for (n, byte) in canvas.bytes().iter_mut().enumerate() {
            *byte = (n * 7 + n / 256) as u8;
        }
        canvas
    }

    fn assert_same_colors(one: &Canvas, other: &Canvas) {
        let pixels = one.read().as_chunks::<4>().0.iter();
        for (n, (one, other)) in pixels.zip(other.read().as_chunks::<4>().0).enumerate() {
            let same = (0..3).all(|color| one[color].abs_diff(other[color]) <= 1);
            assert!(same, "pixel {n}: {one:?} and {other:?}");
        }
    }

    #[test]
    fn colors_mix_like_the_ones_of_windows() {
        // Small ones, one that threads share, and heights that they can't share evenly.
        for (width, height) in [(1, 1), (3, 2), (50, 3), (64, 64), (333, 1001), (260, 1027)] {
            for (color, opacity) in [([0; 3], 0.4), ([0x37, 0x7a, 0xf6], 0.22)] {
                let mut one = Canvas::new(1, 1).unwrap();
                let [r, g, b] = color;
                one.bytes().copy_from_slice(&[b, g, r, 255]);
                let opaque = (opacity * 255.0f32).round() as u8;

                let old = colorful(width, height);
                blend(old.dc, 0, 0, width, height, &one, opaque, false);
                let mut new = colorful(width, height);
                let whole = RECT {
                    left: -5,
                    top: -1,
                    right: width + 9,
                    bottom: height + 1,
                };
                new.tint(whole, color, opacity);
                assert_same_colors(&new, &old);
                if color == [0; 3] {
                    let mut dimmed = Canvas::new(width, height).unwrap();
                    dimmed.dim(&colorful(width, height), opacity);
                    assert_same_colors(&dimmed, &old);
                }
            }
        }
    }

    #[test]
    fn a_tint_stays_in_its_area() {
        let before = colorful(700, 903);
        let mut canvas = colorful(700, 903);
        let area = RECT {
            left: 10,
            top: 7,
            right: 690,
            bottom: 900,
        };
        canvas.tint(area, [255, 0, 0], 0.5);
        let old = blended(&before, area);
        assert_same_colors(&canvas, &old);
        for (x, y) in [(9, 7), (10, 6), (690, 7), (10, 900)] {
            let at = (y * 700 + x) * 4;
            assert_eq!(canvas.read()[at..at + 4], before.read()[at..at + 4]);
        }
        // Nothing of it is there.
        canvas.tint(RECT { right: 5, ..area }, [255; 3], 1.0);
        assert_same_colors(&canvas, &old);
    }

    fn blended(from: &Canvas, area: RECT) -> Canvas {
        let to = Canvas::new(from.width, from.height).unwrap();
        let whole = RECT {
            left: 0,
            top: 0,
            right: from.width,
            bottom: from.height,
        };
        from.copy_to(to.dc, whole, (0, 0));
        let mut red = Canvas::new(1, 1).unwrap();
        red.bytes().copy_from_slice(&[0, 0, 255, 255]);
        let size = (area.right - area.left, area.bottom - area.top);
        blend(to.dc, area.left, area.top, size.0, size.1, &red, 128, false);
        to
    }
}
