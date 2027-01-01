//! Saves pictures again in another format or size, next to the original. An original is never changed.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use super::{
    files::{self, Format},
    picture::Picture,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    pub format: Format,
    pub jpeg_quality: u8,
    /// The most pixels on the longer side. Smaller pictures are not enlarged.
    pub longest: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub path: PathBuf,
    /// In bytes.
    pub before: u64,
    pub after: u64,
}

/// What such a photo contains about its camera and its place is not written again.
pub fn convert(from: &Path, wish: Wish) -> Result<Done, String> {
    let picture = files::open(from)?;
    let picture = match wish.longest {
        Some(longest) => resized(&picture, longest)?,
        None => picture,
    };
    let bytes = files::encode(&picture, wish.format, wish.jpeg_quality)?;
    let (Some(folder), Some(name)) = (from.parent(), from.file_stem()) else {
        return Err("This is not a file.".into());
    };
    Ok(Done {
        path: files::save_new(folder, &name.to_string_lossy(), wish.format, &bytes)?,
        before: fs::metadata(from).map_or(0, |data| data.len()),
        after: bytes.len() as u64,
    })
}

/// How the new files of these would be called now, if they are converted one after the other.
pub fn names(files: &[PathBuf], format: Format) -> Vec<String> {
    let mut given = HashSet::new();
    let name = |file: &PathBuf| {
        let (folder, name) = (file.parent()?, file.file_stem()?.to_string_lossy());
        let mut all = files::NUMBERS.map(|number| {
            let name = files::numbered(&name, number, format.extension());
            (folder.join(&name), name)
        });
        let free = all.find(|(path, _)| path.symlink_metadata().is_err() && !given.contains(path));
        let (path, name) = free?;
        given.insert(path);
        Some(name)
    };
    files
        .iter()
        .map(name)
        .map(Option::unwrap_or_default)
        .collect()
}

/// For each new pixel of a side: the first old one, and how much each counts from there on.
fn shares(old: u32, new: u32) -> Vec<(usize, Vec<f32>)> {
    let step = f64::from(old) / f64::from(new);
    (0..new)
        .map(|at| {
            let start = f64::from(at) * step;
            let end = (start + step).min(old.into());
            let first = start as u32;
            let last = (end.ceil() as u32).clamp(first + 1, old);
            let share = |pixel: u32| {
                let inside = end.min(f64::from(pixel) + 1.0) - start.max(pixel.into());
                (inside.max(0.0) / step) as f32
            };
            (first as usize, (first..last).map(share).collect())
        })
        .collect()
}

/// Smaller, with the same proportions. Each new pixel is the exact average of what it covers.
pub fn resized(picture: &Picture, longest: u32) -> Result<Picture, String> {
    let (width, height) = picture.size();
    let long = width.max(height);
    if long <= longest || longest == 0 {
        return Ok(picture.clone());
    }
    let shrink = |side: u32| {
        let new = (u64::from(side) * u64::from(longest) + u64::from(long) / 2) / u64::from(long);
        (new as u32).max(1)
    };
    let (new_width, new_height) = (shrink(width), shrink(height));
    let columns = shares(width, new_width);
    let old_row = width as usize * 4;
    let mut rgba = Vec::with_capacity(new_width as usize * new_height as usize * 4);
    // One new row, with alpha multiplied in, so that clear pixels give no color.
    let mut sums = vec![[0f32; 4]; new_width as usize];
    for (first, rows) in shares(height, new_height) {
        sums.fill([0.0; 4]);
        for (row, down) in (first..).zip(rows) {
            let pixels = picture.rgba()[row * old_row..][..old_row]
                .as_chunks::<4>()
                .0;
            for (sum, (first, across)) in sums.iter_mut().zip(&columns) {
                for (pixel, across) in pixels[*first..].iter().zip(across) {
                    let alpha = f32::from(pixel[3]) * across * down;
                    for (sum, value) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += f32::from(*value) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
        }
        rgba.extend(sums.iter().flat_map(|[red, green, blue, alpha]| {
            let color = |sum: &f32| (sum / alpha.max(f32::MIN_POSITIVE)).round() as u8;
            [color(red), color(green), color(blue), alpha.round() as u8]
        }));
    }
    Picture::new(new_width, new_height, rgba)
}

/// As people write it: 640 KB, 2.4 MB.
pub fn size_text(bytes: u64) -> String {
    let thousand = |unit: u64| bytes as f64 / unit as f64;
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..999_500 => format!("{:.0} KB", thousand(1_000)),
        _ => format!("{:.1} MB", thousand(1_000_000)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WISH: Wish = Wish {
        format: Format::Jpeg,
        jpeg_quality: 90,
        longest: None,
    };

    fn plain(width: u32, height: u32, pixel: [u8; 4]) -> Picture {
        Picture::new(width, height, pixel.repeat((width * height) as usize)).unwrap()
    }

    #[test]
    fn a_picture_is_saved_again_next_to_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("My photo.v2.png");
        let picture = plain(300, 200, [200, 30, 30, 255]);
        let bytes = files::encode(&picture, Format::Png, 0).unwrap();
        fs::write(&from, &bytes).unwrap();
        let done = convert(&from, WISH).unwrap();
        assert_eq!(done.path, folder.path().join("My photo.v2.jpg"));
        assert_eq!(done.before, bytes.len() as u64);
        assert_eq!(done.after, fs::metadata(&done.path).unwrap().len());
        assert_eq!(files::open(&done.path).unwrap().size(), (300, 200));
        // The same format again never replaces the original.
        let small = Wish {
            format: Format::Png,
            longest: Some(150),
            ..WISH
        };
        let done = convert(&from, small).unwrap();
        assert_eq!(done.path, folder.path().join("My photo.v2 2.png"));
        let small = files::open(&done.path).unwrap();
        assert_eq!(small, plain(150, 100, [200, 30, 30, 255]));
        assert_eq!(fs::read(&from).unwrap(), bytes);
    }

    #[test]
    fn what_is_no_picture_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("notes.txt");
        fs::write(&from, "no picture").unwrap();
        for bad in [
            &from,
            &folder.path().join("gone.png"),
            folder.path(),
            Path::new("/"),
        ] {
            assert!(convert(bad, WISH).is_err(), "{}", bad.display());
        }
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn smaller_pictures_are_averages() {
        let (black, white) = ([0, 0, 0, 255], [255; 4]);
        let stripes = Picture::new(4, 1, [black, white, white, white].concat()).unwrap();
        let half = resized(&stripes, 2).unwrap();
        assert_eq!(half.rgba(), [[128, 128, 128, 255], white].concat());
        // A third of the second pixel belongs to the first new one.
        let three = Picture::new(3, 1, [black, white, white].concat()).unwrap();
        let two = resized(&three, 2).unwrap();
        assert_eq!(two.size(), (2, 1));
        assert_eq!(two.rgba()[0], 85);
        // Clear pixels have no color to give.
        let clear = Picture::new(2, 1, [[255, 0, 0, 255], [0, 255, 0, 0]].concat()).unwrap();
        assert_eq!(resized(&clear, 1).unwrap().rgba(), [255, 0, 0, 128]);
        // Never larger, and never without any pixel.
        assert_eq!(resized(&half, 100).unwrap(), half);
        assert_eq!(
            resized(&plain(3000, 1, white), 10).unwrap(),
            plain(10, 1, white)
        );
    }

    #[test]
    fn sizes_are_short() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (1_000, "1 KB"),
            (999_499, "999 KB"),
            (999_500, "1.0 MB"),
            (2_449_000, "2.4 MB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }

    proptest::proptest! {
        #[test]
        fn one_color_stays_one_color(
            width in 1..200u32,
            height in 1..200u32,
            longest in 1..200u32,
            pixel: [u8; 3],
        ) {
            let pixel = [pixel[0], pixel[1], pixel[2], 255];
            let new = resized(&plain(width, height, pixel), longest).unwrap();
            let (new_width, new_height) = new.size();
            assert_eq!(new_width.max(new_height), longest.min(width.max(height)));
            assert_eq!(new, plain(new_width, new_height, pixel));
        }
    }

    #[test]
    fn the_names_are_known_before() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        fs::write(path("b.jpg"), "here already").unwrap();
        let all = ["a.png", "a.webp", "b.png"].map(path);
        assert_eq!(names(&all, Format::Jpeg), ["a.jpg", "a 2.jpg", "b 2.jpg"]);
        for file in &all {
            let bytes = files::encode(&plain(4, 4, [1, 2, 3, 255]), Format::Png, 0).unwrap();
            fs::write(file, bytes).unwrap();
        }
        let made = all.map(|file| convert(&file, WISH).unwrap().path);
        assert_eq!(made, ["a.jpg", "a 2.jpg", "b 2.jpg"].map(path));
    }
}
