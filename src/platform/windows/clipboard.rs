//! Pictures and text on the clipboard.
//!
//! Pictures go there as PNG, which keeps every pixel and its opacity, and as the plain picture
//! that every program understands.

use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        Graphics::Gdi::{
            BI_BITFIELDS, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
            StretchDIBits,
        },
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
                GetClipboardFormatNameW, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_DIB, CF_UNICODETEXT},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
    core::{PCWSTR, w},
};

use super::{paint::Canvas, system::reason};
use crate::core::{
    clip::{self, Clip},
    files::{self, Format},
    history::Look,
    picture::{Picture, byte_size},
};

fn png_format() -> u32 {
    format(w!("PNG"))
}

/// `name` is a constant.
fn format(name: PCWSTR) -> u32 {
    // SAFETY: constants end with a zero. The same name always gives the same number.
    unsafe { RegisterClipboardFormatW(name) }
}

const HTML: PCWSTR = w!("HTML Format");
const RTF: PCWSTR = w!("Rich Text Format");

/// The clipboard, for as long as this lives. Nobody else can use it meanwhile.
struct Open {
    window: HWND,
}

impl Open {
    fn new() -> Result<Self, String> {
        // SAFETY: plain values. The clipboard needs an owner, and `Drop` ends both.
        unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
            .map_err(|error| reason(&error))?;
            // Another program may be reading it just now.
            for _ in 0..20 {
                if OpenClipboard(Some(window)).is_ok() {
                    return Ok(Self { window });
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let _ = DestroyWindow(window);
            Err("Another program is using the clipboard.".into())
        }
    }

    fn read(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the memory belongs to the clipboard and stays while it is open.
        unsafe {
            IsClipboardFormatAvailable(format).ok()?;
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    /// Whether the program that copied this does not want it to be kept.
    fn is_secret(&self) -> bool {
        let mut number = 0;
        loop {
            // SAFETY: it is open.
            number = unsafe { EnumClipboardFormats(number) };
            if number == 0 {
                break;
            }
            let mut name = [0; 128];
            // SAFETY: the name fits, or is cut. Formats of Windows itself have none.
            let length = unsafe { GetClipboardFormatNameW(number, &mut name) };
            let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
            if clip::is_secret(&name) {
                return true;
            }
        }
        // Here only a zero means no.
        let allowed = self.read(format(w!("CanIncludeInClipboardHistory")));
        allowed.is_some_and(|bytes| bytes.iter().take(4).all(|byte| *byte == 0))
    }

    fn clear(&self) -> Result<(), String> {
        // SAFETY: it is open.
        unsafe { EmptyClipboard() }.map_err(|_| refused())
    }

    fn write(&self, format: u32, bytes: &[u8]) -> Result<(), String> {
        // SAFETY: the memory is as long as `bytes`. Once accepted, it belongs to the clipboard.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| refused())?;
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(refused());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
                return Err(refused());
            }
            Ok(())
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: `new` opened it and made the window.
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.window);
        }
    }
}

fn refused() -> String {
    "Windows did not accept the copy.".into()
}

pub fn copy_picture(picture: &Picture) -> Result<(), String> {
    let png = files::encode(picture, Format::Png, 0)?;
    let plain = to_plain(picture)?;
    let board = Open::new()?;
    board.clear()?;
    board.write(png_format(), &png)?;
    board.write(CF_DIB.0.into(), &plain)
}

pub fn copy_text(text: &str) -> Result<(), String> {
    copy_with_look(text, None)
}

/// Text that histories leave out, such as a password. Windows keeps none itself then, and sends none to the
/// user's other computers.
pub fn copy_secret(text: &str) -> Result<(), String> {
    let board = Open::new()?;
    board.clear()?;
    // Nobody else sees the clipboard before it is closed. Without the marks, there is no text.
    board.write(
        format(w!("ExcludeClipboardContentFromMonitorProcessing")),
        &[1],
    )?;
    for no in [
        w!("CanIncludeInClipboardHistory"),
        w!("CanUploadToCloudClipboard"),
    ] {
        board.write(format(no), &0_u32.to_le_bytes())?;
    }
    board.write(CF_UNICODETEXT.0.into(), &to_wide(text))
}

pub fn copy_with_look(text: &str, look: Option<&Look>) -> Result<(), String> {
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let board = Open::new()?;
    board.clear()?;
    board.write(CF_UNICODETEXT.0.into(), &to_wide(&text))?;
    // Without it, the text is still worth having.
    let _ = match look {
        Some(Look::Html(html)) => board.write(format(HTML), &clip::to_windows_html(html)),
        Some(Look::Rtf(rtf)) => board.write(format(RTF), rtf),
        None => Ok(()),
    };
    Ok(())
}

fn to_wide(text: &str) -> Vec<u8> {
    let letters = text.encode_utf16().chain([0]);
    letters.flat_map(u16::to_le_bytes).collect()
}

/// Text ends with a zero, and the memory behind that can be longer.
fn from_wide(bytes: &[u8]) -> String {
    let letters = bytes.as_chunks::<2>().0.iter();
    let letters: Vec<u16> = letters
        .map(|two| u16::from_le_bytes(*two))
        .take_while(|letter| *letter != 0)
        .collect();
    String::from_utf16_lossy(&letters).replace("\r\n", "\n")
}

/// What another program has copied, for the history.
pub fn copied() -> Clip {
    // Everything comes from one opening, so that no secret can take its place in between.
    let raw = {
        let Ok(board) = Open::new() else {
            return Clip::Nothing;
        };
        if board.is_secret() {
            return Clip::Nothing;
        }
        let text = board.read(CF_UNICODETEXT.0.into());
        let look = || {
            let html = board.read(format(HTML));
            let html = html.and_then(|html| clip::from_windows_html(&html));
            clip::look(html, || {
                let mut rtf = board.read(format(RTF))?;
                // As with text.
                let end = rtf.iter().position(|byte| *byte == 0);
                rtf.truncate(end.unwrap_or(rtf.len()));
                Some(rtf)
            })
        };
        if let Some(text) = Clip::text(text.map(|text| from_wide(&text)), look) {
            return text;
        }
        RawPicture::take(&board)
    };
    raw.read().map_or(Clip::Nothing, Clip::Picture)
}

/// The PNG that boomrust has just put on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    Open::new().ok()?.read(png_format())
}

pub fn picture() -> Result<Picture, String> {
    let raw = RawPicture::take(&Open::new()?);
    raw.read()
}

/// As it is on the clipboard. Others can use that again while this is read.
enum RawPicture {
    None,
    Png(Vec<u8>),
    Plain(Vec<u8>),
}

impl RawPicture {
    fn take(board: &Open) -> Self {
        // Windows makes a plain one from other kinds of pictures.
        let plain = || board.read(CF_DIB.0.into()).map(Self::Plain);
        let png = board.read(png_format()).map(Self::Png);
        png.or_else(plain).unwrap_or(Self::None)
    }

    fn read(&self) -> Result<Picture, String> {
        match self {
            Self::Png(png) => files::decode(png),
            Self::Plain(plain) => from_plain(plain),
            Self::None => Err("There is no picture on the clipboard.".into()),
        }
    }
}

const HEADER: usize = size_of::<BITMAPINFOHEADER>();

/// A picture from the bottom up, as every program expects. It has no opacity, so it lies on
/// white.
fn to_plain(picture: &Picture) -> Result<Vec<u8>, String> {
    let (width, height) = picture.size();
    let bytes = byte_size(width, height)?;
    let mut plain = Vec::with_capacity(HEADER + bytes);
    for number in [HEADER as u32, width, height, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        plain.extend(number.to_le_bytes());
    }
    let row = width as usize * 4;
    for line in picture.rgba().chunks_exact(row).rev() {
        for [r, g, b, a] in line.as_chunks::<4>().0 {
            let a = u32::from(*a);
            let on_white = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
            plain.extend([on_white(*b), on_white(*g), on_white(*r), 255]);
        }
    }
    Ok(plain)
}

/// Reads such a picture from another program. Nothing it says about itself is taken on trust.
fn from_plain(bytes: &[u8]) -> Result<Picture, String> {
    let broken = || "The picture on the clipboard is damaged.".to_string();
    let number = |at: usize| {
        let part = bytes.get(at..at + 4).ok_or_else(broken)?;
        Ok::<_, String>(u32::from_le_bytes(part.try_into().expect("four bytes")))
    };
    let header = number(0)? as usize;
    let (width, height) = (number(4)? as i32, number(8)? as i32);
    let bits = number(12)? >> 16;
    let compression = number(16)?;
    let colors = number(32)? as usize;
    if header < HEADER
        || width <= 0
        || height == 0
        || height == i32::MIN
        || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32)
    {
        return Err(broken());
    }
    byte_size(width as u32, height.unsigned_abs())?;
    let masks = match compression {
        c if c == BI_RGB.0 => 0,
        c if c == BI_BITFIELDS.0 && matches!(bits, 16 | 32) => {
            // Longer headers have them inside.
            if header == HEADER { 12 } else { 0 }
        }
        _ => return Err("The picture on the clipboard is of an unusual kind.".into()),
    };
    let most = if bits <= 8 { 1 << bits } else { 0 };
    let colors = match (colors, bits) {
        (0, _) => most,
        (colors, ..=8) if colors > most => return Err(broken()),
        (colors, _) => colors,
    };
    let row = (width as usize * bits as usize).div_ceil(32) * 4;
    let start = colors
        .checked_mul(4)
        .and_then(|table| table.checked_add(header + masks))
        .ok_or_else(broken)?;
    let length = row * height.unsigned_abs() as usize;
    let pixels = bytes
        .get(start..)
        .filter(|pixels| pixels.len() >= length)
        .ok_or_else(broken)?;

    // Windows reads the header as whole numbers, so it has to lie where those can.
    let head: Vec<u32> = bytes[..start]
        .chunks(4)
        .map(|part| {
            let mut four = [0; 4];
            four[..part.len()].copy_from_slice(part);
            u32::from_le_bytes(four)
        })
        .collect();
    let lines = height.abs();
    let mut canvas = Canvas::new(width, lines).ok_or("There is not enough memory.")?;
    // SAFETY: the header and its colors are complete, and `pixels` is as long as they say.
    let done = unsafe {
        StretchDIBits(
            canvas.dc,
            0,
            0,
            width,
            lines,
            0,
            0,
            width,
            lines,
            Some(pixels.as_ptr().cast()),
            head.as_ptr().cast::<BITMAPINFO>(),
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    if done == 0 {
        return Err(broken());
    }
    let rgba = canvas.bytes().as_chunks::<4>().0;
    let rgba = rgba.iter().flat_map(|[b, g, r, _]| [*r, *g, *b, 255]);
    Picture::new(width as u32, lines as u32, rgba.collect())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn sample() -> Picture {
        let rgba = (0..64u8).flat_map(|n| [n * 4, 255 - n * 4, n * 3, 255]);
        Picture::new(8, 8, rgba.collect()).unwrap()
    }

    // The tests leave the user's own clipboard alone.

    #[test]
    fn a_plain_picture_comes_back_exactly() {
        assert_eq!(from_plain(&to_plain(&sample()).unwrap()).unwrap(), sample());
        let clear = Picture::new(1, 1, vec![9, 9, 9, 0]).unwrap();
        let white = from_plain(&to_plain(&clear).unwrap()).unwrap();
        assert_eq!(white.rgba(), [255; 4]);
    }

    #[test]
    fn text_ends_with_its_zero() {
        let bytes: Vec<u8> = "a\r\nö\0rest"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(from_wide(&bytes), "a\nö");
        assert_eq!(from_wide(&[97]), "");
    }

    fn header(width: i32, height: i32, bits: u32, compression: u32, colors: u32) -> Vec<u8> {
        let numbers = [40, width as u32, height as u32, 1 | bits << 16, compression];
        let numbers = numbers.into_iter().chain([0, 0, 0, colors, 0]);
        numbers.flat_map(u32::to_le_bytes).collect()
    }

    #[test]
    fn other_kinds_can_be_read() {
        // 24 bits, from the top down. Each line has a length that four divides.
        let mut plain = header(1, -2, 24, 0, 0);
        plain.extend([3, 2, 1, 0, 6, 5, 4, 0]);
        let picture = from_plain(&plain).unwrap();
        assert_eq!(picture.rgba(), [1, 2, 3, 255, 4, 5, 6, 255]);
        // One bit, with two colors.
        let mut plain = header(2, 1, 1, 0, 2);
        plain.extend([30, 20, 10, 0, 60, 50, 40, 0, 0b0100_0000, 0, 0, 0]);
        let picture = from_plain(&plain).unwrap();
        assert_eq!(picture.rgba(), [10, 20, 30, 255, 40, 50, 60, 255]);
        // 32 bits with masks after the header, red and blue the other way around.
        let mut plain = header(1, 1, 32, 3, 0);
        plain.extend(
            [0xffu32, 0xff00, 0x00ff_0000]
                .map(u32::to_le_bytes)
                .concat(),
        );
        plain.extend([1, 2, 3, 0]);
        assert_eq!(from_plain(&plain).unwrap().rgba(), [1, 2, 3, 255]);
    }

    proptest! {
        #[test]
        fn a_damaged_picture_gives_a_reason(
            width in -3i32..9, height in -9i32..9, colors in 0u32..300, more in 0usize..400,
            bits in prop::sample::select(vec![0u32, 1, 4, 8, 16, 24, 32, 64]),
            compression in 0u32..5, header_size in prop::sample::select(vec![0u32, 12, 40, 108, 124, u32::MAX]),
        ) {
            let mut plain = header(width, height, bits, compression, colors);
            plain[..4].copy_from_slice(&header_size.to_le_bytes());
            plain.extend((0..more).map(|n| n as u8));
            if let Ok(picture) = from_plain(&plain) {
                prop_assert_eq!(picture.size(), (width as u32, height.unsigned_abs()));
            }
            for length in 0..40 {
                prop_assert!(from_plain(&plain[..length]).is_err());
            }
        }
    }
}
