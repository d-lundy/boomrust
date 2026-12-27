//! Finds text in a picture with Tesseract, if it is installed. It works offline.

use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
};

use image::{RgbaImage, imageops};

use crate::core::{
    files::{self, Format},
    picture::Picture,
};

const PROGRAM: &str = "tesseract";
const MISSING: &str = "boomrust reads text with Tesseract, which is not installed. Install the \
                       package \"tesseract-ocr\" (\"tesseract\" on Fedora and Arch), and try again.";

/// What the user has to do before text can be read, as far as that is known without trying.
pub fn problem() -> Option<&'static str> {
    let folders = std::env::var_os("PATH").unwrap_or_default();
    let is_there = std::env::split_paths(&folders).any(|folder| folder.join(PROGRAM).is_file());
    (!is_there).then_some(MISSING)
}

/// The text in the picture, one line per line. Takes up to a few seconds, so call it from
/// a background thread.
pub fn recognize(picture: &Picture) -> Result<String, String> {
    let failed = |error: std::io::Error| match error.kind() {
        ErrorKind::NotFound => MISSING.into(),
        _ => files::reason(&error),
    };
    let list = Command::new(PROGRAM)
        .arg("--list-langs")
        .output()
        .map_err(failed)?;
    let languages = languages(&String::from_utf8_lossy(&list.stdout)).ok_or(
        "Tesseract has no language yet. Install one, for example the package \
         \"tesseract-ocr-eng\", and try again.",
    )?;
    let png = files::encode(&enlarged(picture)?, Format::Png, 0)?;
    let mut child = Command::new(PROGRAM)
        .args(["stdin", "stdout", "--dpi", "192", "-l", &languages])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let input = child.stdin.take();
    // Tesseract reads everything before it writes anything.
    let sent = input.map_or(Ok(()), |mut input| input.write_all(&png));
    let output = child.wait_with_output().map_err(failed)?;
    if !output.status.success() || sent.is_err() {
        return Err("Tesseract could not read this picture.".into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let lines = text.lines().map(str::trim_end);
    // It puts an empty line after every block, and a page break at the end.
    let lines: Vec<_> = lines.filter(|line| !line.trim().is_empty()).collect();
    Ok(lines.join("\n"))
}

/// Tesseract expects printed pages, on which letters have more pixels than on most screens.
fn enlarged(picture: &Picture) -> Result<Picture, String> {
    const LARGE: u64 = 8_000_000;
    let (width, height) = picture.size();
    if u64::from(width) * u64::from(height) * 4 > LARGE {
        return Ok(picture.clone());
    }
    let image = RgbaImage::from_raw(width, height, picture.rgba().to_vec())
        .ok_or("The picture could not be prepared.")?;
    let large = imageops::resize(
        &image,
        width * 2,
        height * 2,
        imageops::FilterType::Triangle,
    );
    Picture::new(width * 2, height * 2, large.into_raw())
}

/// The installed languages, from what `--list-langs` prints.
fn languages(list: &str) -> Option<String> {
    /// Each one takes time.
    const MOST: usize = 4;
    let names = list.lines().skip(1).map(str::trim);
    // Two of them find out how a page is turned and read formulas.
    let mut names: Vec<_> = names
        .filter(|name| !name.is_empty() && !matches!(*name, "osd" | "equ" | "snum"))
        .collect();
    // English is part of most screens.
    names.sort_by_key(|name| *name != "eng");
    names.truncate(MOST);
    (!names.is_empty()).then(|| names.join("+"))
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
    fn languages_are_found() {
        let list = "List of available languages in \"/usr/share\" (3):\ndeu\neng\nosd\n";
        assert_eq!(languages(list).unwrap(), "eng+deu");
        assert_eq!(languages("List (1):\nosd\n"), None);
        assert_eq!(languages(""), None);
    }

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
        let found = recognize(&picture);
        if std::env::var_os("CI").is_none() && found == Err(MISSING.into()) {
            return;
        }
        assert_eq!(found.unwrap(), text);
        let blank = Picture::new(100, 100, vec![255; 40_000]).unwrap();
        assert_eq!(recognize(&blank).unwrap(), "");
    }
}
