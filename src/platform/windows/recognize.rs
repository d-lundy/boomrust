//! Finds text in a picture with the recognition that Windows has. It works offline.

use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};

use super::system::reason;
use crate::core::picture::Picture;

/// What the user has to do before text can be read, as far as that is known without trying.
pub fn problem() -> Option<&'static str> {
    None
}

/// The text in the picture, one line per line. Takes up to a few seconds, so call it from
/// a background thread.
pub fn recognize(picture: &Picture) -> Result<String, String> {
    // SAFETY: plain values. If the thread is set up already, this changes nothing.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
        "Windows can't read text in your languages yet. In Settings, open Time & language, then \
         Language & region, and add optical character recognition to one of them."
            .to_string()
    })?;
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let read = |picture: &Picture| -> windows::core::Result<Vec<String>> {
        let (width, height) = picture.size();
        let bgra: Vec<u8> = picture
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|[r, g, b, a]| [*b, *g, *r, *a])
            .collect();
        let bytes = CryptographicBuffer::CreateFromByteArray(&bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &bytes,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )?;
        let found = engine.RecognizeAsync(&bitmap)?.join()?;
        let lines = found.Lines()?;
        lines
            .into_iter()
            .map(|line| Ok(without_gaps(&line.Text()?.to_string())))
            .collect()
    };
    let (width, height) = picture.size();
    if width <= most && height <= most {
        return read(picture)
            .map(|lines| lines.join("\n"))
            .map_err(|error| reason(&error));
    }
    let small = shrink(picture, most)?;
    read(&small)
        .map(|lines| lines.join("\n"))
        .map_err(|error| reason(&error))
}

fn shrink(picture: &Picture, most: u32) -> Result<Picture, String> {
    use image::{RgbaImage, imageops};
    let (width, height) = picture.size();
    let by = f64::from(most) / f64::from(width.max(height));
    let side = |side: u32| ((f64::from(side) * by) as u32).clamp(1, most);
    let image = RgbaImage::from_raw(width, height, picture.rgba().to_vec())
        .ok_or("The picture could not be prepared.")?;
    let filter = imageops::FilterType::Triangle;
    let small = imageops::resize(&image, side(width), side(height), filter);
    Picture::new(small.width(), small.height(), small.into_raw())
}

/// Windows puts a space between all words, and takes each sign of Chinese and Japanese for one.
fn without_gaps(line: &str) -> String {
    let is_wide = |letter: char| {
        matches!(letter,
            '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
                | '\u{ff00}'..='\u{ffef}')
    };
    let letters: Vec<char> = line.chars().collect();
    let mut text = String::new();
    for (at, letter) in letters.iter().enumerate() {
        let is_gap = *letter == ' '
            && at > 0
            && is_wide(letters[at - 1])
            && letters.get(at + 1).is_some_and(|next| is_wide(*next));
        if !is_gap {
            text.push(*letter);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{
            document::{Document, Shape},
            geometry::point,
            render::{Renderer, TextEngine},
        },
        platform::text::SystemText,
    };

    #[test]
    fn text_drawn_by_boomrust_is_recognized() {
        let white = Picture::new(700, 200, vec![255; 700 * 200 * 4]).unwrap();
        let mut document = Document::new(white);
        let text = "Invoice 4711\nThank you";
        let shape = Shape::Text {
            at: point(20.0, 20.0),
            text: text.into(),
            size: SystemText.measure(text, 48.0, &Default::default()),
            turned: Default::default(),
            font: Default::default(),
        };
        document.add(shape, [0; 3], 48.0);
        let picture = Renderer::default().export(&document, &SystemText);
        assert_eq!(recognize(&picture).unwrap(), text);
    }

    #[test]
    fn a_blank_picture_has_no_text() {
        let blank = Picture::new(100, 100, vec![255; 40_000]).unwrap();
        assert_eq!(recognize(&blank).unwrap(), "");
    }

    #[test]
    fn only_gaps_between_chinese_signs_go_away() {
        assert_eq!(without_gaps("日 本 語 is fun"), "日本語 is fun");
        assert_eq!(without_gaps("a b"), "a b");
    }
}
