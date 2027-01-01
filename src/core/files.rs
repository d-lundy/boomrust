//! Reading and writing picture files.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageError, ImageFormat, Limits,
    codecs::{
        jpeg::{JpegDecoder, JpegEncoder},
        png::PngDecoder,
        webp::{WebPDecoder, WebPEncoder},
    },
};

use super::picture::{MAX_SIDE, Picture, byte_size};

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_EXTRA_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Png,
    Jpeg,
    WebP,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Png, Self::Jpeg, Self::WebP];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::WebP => "WebP",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::WebP),
            _ => None,
        }
    }

    pub fn of_path(path: &Path) -> Option<Self> {
        Self::from_extension(path.extension()?.to_str()?)
    }
}

/// Says in plain words why something with a file did not work.
pub fn reason(error: &io::Error) -> String {
    use io::ErrorKind;
    let text = match error.kind() {
        ErrorKind::NotFound => "The file or folder does not exist.",
        ErrorKind::PermissionDenied => "boomrust is not allowed to use this file or folder.",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "The disk is full.",
        ErrorKind::ReadOnlyFilesystem => "This disk can only be read.",
        _ => {
            let text = error.to_string();
            // The system's sentence is useful, its number is not.
            return match text.split_once(" (os error") {
                Some((text, _)) => format!("{text}."),
                None => text,
            };
        }
    };
    text.into()
}

/// The library's own errors are written for programmers.
fn unreadable(error: &ImageError) -> String {
    match error {
        ImageError::Limits(_) => "The picture is too large.",
        ImageError::Unsupported(_) => "boomrust can't read this kind of picture.",
        _ => "The file is damaged or not a complete picture.",
    }
    .into()
}

pub fn open(path: &Path) -> Result<Picture, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| {
            if !file.metadata()?.is_file() {
                return Err(io::Error::other("This is not a file."));
            }
            file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)
        })
        .map_err(|error| match path.is_dir() {
            // Windows only says that this is not allowed.
            true => "This is not a file.".into(),
            false => reason(&error),
        })?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("The file is too large.".into());
    }
    decode(&bytes)
}

/// Reads a PNG, JPEG or WebP picture. The bytes may come from anywhere.
pub fn decode(bytes: &[u8]) -> Result<Picture, String> {
    // Until the size is known, memory is needed only for things like a color profile. A small
    // file can hold a profile that unpacks to a gigabyte.
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_EXTRA_BYTES);

    let read = |error: ImageError| unreadable(&error);
    let bytes = Cursor::new(bytes);
    // Not with `ImageReader`, which brings the code for every format that GPUI asks for.
    let mut decoder: Box<dyn ImageDecoder> = match image::guess_format(bytes.get_ref()) {
        Ok(ImageFormat::Png) => {
            Box::new(PngDecoder::with_limits(bytes, limits.clone()).map_err(read)?)
        }
        Ok(ImageFormat::Jpeg) => Box::new(JpegDecoder::new(bytes).map_err(read)?),
        Ok(ImageFormat::WebP) => Box::new(WebPDecoder::new(bytes).map_err(read)?),
        _ => return Err("boomrust opens PNG, JPEG and WebP pictures.".into()),
    };
    decoder.set_limits(limits.clone()).map_err(read)?;
    let (width, height) = decoder.dimensions();
    byte_size(width, height)?;
    limits.max_alloc = Some(decoder.total_bytes() * 2 + MAX_EXTRA_BYTES);
    decoder.set_limits(limits).map_err(read)?;
    let profile = decoder.icc_profile().ok().flatten();
    let profile = profile.filter(|profile| profile.len() as u64 <= MAX_EXTRA_BYTES);
    let turned = decoder.orientation().map_err(read)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(read)?;
    picture.apply_orientation(turned);

    let picture = picture.into_rgba8();
    let (width, height) = picture.dimensions();
    let mut rgba = picture.into_raw();
    if let Some(profile) = profile {
        to_srgb(&mut rgba, &profile);
    }
    Picture::new(width, height, rgba)
}

/// Converts colors from an embedded profile. A profile that cannot be used is ignored,
/// as browsers do.
fn to_srgb(rgba: &mut [u8], profile: &[u8]) {
    use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
    let Ok(from) = ColorProfile::new_from_slice(profile) else {
        return;
    };
    if from.color_space == DataColorSpace::Gray {
        return gray_to_srgb(rgba, &from);
    }
    if from.color_space != DataColorSpace::Rgb {
        return;
    }
    let Ok(transform) = from.create_transform_8bit(
        Layout::Rgba,
        &ColorProfile::new_srgb(),
        Layout::Rgba,
        TransformOptions::default(),
    ) else {
        return;
    };
    let mut row = Vec::new();
    for pixels in rgba.chunks_mut(4 * 4096) {
        row.clear();
        row.extend_from_slice(pixels);
        if transform.transform(&row, pixels).is_err() {
            pixels.copy_from_slice(&row);
            return;
        }
    }
}

fn gray_to_srgb(rgba: &mut [u8], from: &moxcms::ColorProfile) {
    use moxcms::{ColorProfile, Layout, TransformOptions};
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let Ok(transform) = from.create_transform_8bit(Layout::Gray, &srgb, Layout::Rgb, options)
    else {
        return;
    };
    let all: [u8; 256] = std::array::from_fn(|gray| gray as u8);
    let mut new = [0; 3 * 256];
    if transform.transform(&all, &mut new).is_err() {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        // A picture with colors has the wrong profile then.
        if pixel[0] == pixel[1] && pixel[1] == pixel[2] {
            let at = usize::from(pixel[0]) * 3;
            pixel[..3].copy_from_slice(&new[at..at + 3]);
        }
    }
}

pub fn encode(picture: &Picture, format: Format, jpeg_quality: u8) -> Result<Vec<u8>, String> {
    let (width, height) = picture.size();
    let mut out = Vec::new();
    match format {
        Format::Png => return encode_png(picture),
        Format::WebP => WebPEncoder::new_lossless(&mut out).write_image(
            picture.rgba(),
            width,
            height,
            ExtendedColorType::Rgba8,
        ),
        // JPEG has no transparency, so show the picture on white.
        Format::Jpeg => JpegEncoder::new_with_quality(&mut out, jpeg_quality.clamp(1, 100))
            .write_image(
                &on_white(picture.rgba()),
                width,
                height,
                ExtendedColorType::Rgb8,
            ),
    }
    .map_err(|_| not_as(format))?;
    Ok(out)
}

fn not_as(format: Format) -> String {
    let name = format.name();
    format!("The picture can't be saved as {name}. It may be too large for this format.")
}

/// Unlike the encoder in `image`, this one can mark the colors as sRGB. Without the mark,
/// some apps guess.
pub fn encode_png(picture: &Picture) -> Result<Vec<u8>, String> {
    let (width, height) = picture.size();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(picture.rgba())?;
            writer.finish()
        })
        .map_err(|_| not_as(Format::Png))?;
    Ok(out)
}

fn on_white(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let mix = |c: u8| {
                ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255) as u8
            };
            [mix(r), mix(g), mix(b)]
        })
        .collect()
}

/// A date and time on the user's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The name for a new picture, without its extension. Dots instead of colons, because
/// not every system allows colons.
pub fn name_for(time: LocalTime) -> String {
    format!(
        "boomrust {:04}-{:02}-{:02} at {:02}.{:02}.{:02}",
        time.year, time.month, time.day, time.hour, time.minute, time.second
    )
}

/// Saves under `name`, or `name 2`, `name 3` and so on. Never replaces a file.
pub fn save_new(
    folder: &Path,
    name: &str,
    format: Format,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let (path, mut file) = create_new(folder, name, format.extension())?;
    file.write_all(bytes).map_err(|error| {
        // Do not leave half a picture behind.
        let _ = fs::remove_file(&path);
        reason(&error)
    })?;
    Ok(path)
}

/// `name`, or `name 2`, `name 3` and so on.
pub(super) fn numbered(name: &str, number: usize, extension: &str) -> String {
    match number {
        1 => format!("{name}.{extension}"),
        number => format!("{name} {number}.{extension}"),
    }
}

/// How many of these names are tried.
pub(super) const NUMBERS: std::ops::Range<usize> = 1..10_000;

/// Creates `name`, or `name 2`, `name 3` and so on.
pub(super) fn create_new(
    folder: &Path,
    name: &str,
    extension: &str,
) -> Result<(PathBuf, File), String> {
    for number in NUMBERS {
        let path = folder.join(numbered(name, number, extension));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(reason(&error)),
        }
    }
    Err("There are too many files with this name.".into())
}

pub const VIDEO: &str = "mp4";

/// Moves a finished recording to `folder` as `name`, or `name 2` and so on. Never replaces a
/// file.
pub fn move_new(from: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    // This empty file reserves the name.
    let (path, _) = create_new(folder, name, VIDEO)?;
    move_to(from, &path).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    Ok(path)
}

/// Moves a finished recording to the file the user chose, replacing what is there. After a
/// failure the recording and the old file are both still there.
pub fn move_to(from: &Path, path: &Path) -> Result<(), String> {
    if fs::rename(from, path).is_ok() {
        return Ok(());
    }
    // Renaming does not work from one disk to another.
    let temporary = temporary_beside(path)?;
    fs::copy(from, &temporary)
        .and_then(|_| fs::rename(&temporary, path))
        .map_err(|error| {
            let _ = fs::remove_file(&temporary);
            reason(&error)
        })?;
    let _ = fs::remove_file(from);
    Ok(())
}

/// A hidden name in the same folder, for a file that is not finished yet.
fn temporary_beside(path: &Path) -> Result<PathBuf, String> {
    let folder = path.parent().ok_or("This is not a file path.")?;
    let name = path.file_name().ok_or("This is not a file path.")?;
    let mut temporary = std::ffi::OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{}.tmp", std::process::id()));
    Ok(folder.join(temporary))
}

/// Whether a file has the name of a video that boomrust can trim.
pub fn is_video(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case(VIDEO))
}

/// An MP4 file can be played only if the list of its frames was written, which happens last.
pub fn is_complete_video(file: &mut (impl Read + Seek)) -> bool {
    let mut at = 0u64;
    loop {
        let mut head = [0u8; 8];
        if file.seek(SeekFrom::Start(at)).is_err() || file.read_exact(&mut head).is_err() {
            return false;
        }
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        if &head[4..] == b"moov" {
            return true;
        }
        let size = match size {
            // The real size follows as eight bytes.
            1 => {
                let mut long = [0u8; 8];
                if file.read_exact(&mut long).is_err() {
                    return false;
                }
                u64::from_be_bytes(long)
            }
            size => size.into(),
        };
        // Zero means "until the end of the file". Less than a header is broken.
        let Some(next) = at.checked_add(size).filter(|_| size >= 8) else {
            return false;
        };
        at = next;
    }
}

/// Where to save a picture.
#[derive(Clone, Debug)]
pub enum Target {
    /// A new file in this folder, never replacing one.
    Folder(PathBuf, LocalTime),
    /// The file the user chose. The system has already asked before replacing one.
    File(PathBuf),
}

/// Saves a picture and returns its path. A chosen file's extension decides its format.
pub fn save(
    picture: &Picture,
    target: &Target,
    format: Format,
    jpeg_quality: u8,
) -> Result<PathBuf, String> {
    match target {
        Target::Folder(folder, time) => {
            let bytes = encode(picture, format, jpeg_quality)?;
            save_new(folder, &name_for(*time), format, &bytes)
        }
        Target::File(path) => {
            let format = Format::of_path(path).unwrap_or(format);
            replace(path, &encode(picture, format, jpeg_quality)?)?;
            Ok(path.clone())
        }
    }
}

/// Reads a small text. One that is not there is empty.
pub fn read_text(path: &Path, most: u64) -> Result<String, String> {
    let mut text = String::new();
    match File::open(path) {
        Ok(file) => file
            .take(most + 1)
            .read_to_string(&mut text)
            .map_err(|error| reason(&error))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(text),
        Err(error) => return Err(reason(&error)),
    };
    if text.len() as u64 > most {
        return Err("The file is too large.".into());
    }
    Ok(text)
}

/// Changes a small text, or creates it. A file with the ending `lock` stays next to it.
pub fn rewrite(
    path: &Path,
    most: u64,
    edit: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    let folder = path.parent().ok_or("The file has no folder.")?;
    fs::create_dir_all(folder).map_err(|error| reason(&error))?;
    // Several windows can be open, each in its own process.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(|error| reason(&error))?;
    lock.lock().map_err(|error| reason(&error))?;
    let old = read_text(path, most)?;
    let new = edit(&old)?;
    if new.len() as u64 > most {
        // Nobody could read it again.
        return Err("The file would be too large.".into());
    }
    if new != old || !path.exists() {
        // Follow a link, so that the link itself survives.
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        replace(&path, new.as_bytes())?;
    }
    Ok(())
}

/// Writes a file in one step, replacing what is there. A failure leaves the old file intact.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temporary = temporary_beside(path)?;
    let write = || {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if let Ok(old) = fs::metadata(path) {
            file.set_permissions(old.permissions())?;
        }
        fs::rename(&temporary, path)
    };
    write().map_err(|error: io::Error| {
        if error.kind() != io::ErrorKind::AlreadyExists {
            let _ = fs::remove_file(&temporary);
        }
        reason(&error)
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn pictures() -> impl Strategy<Value = Picture> {
        (1u32..24, 1u32..24).prop_flat_map(|(width, height)| {
            prop::collection::vec(any::<u8>(), (width * height * 4) as usize)
                .prop_map(move |rgba| Picture::new(width, height, rgba).unwrap())
        })
    }

    proptest! {
        #[test]
        fn png_and_webp_keep_every_pixel(picture in pictures()) {
            for format in [Format::Png, Format::WebP] {
                let bytes = encode(&picture, format, 0).unwrap();
                let back = decode(&bytes).unwrap();
                prop_assert_eq!(back.rgba(), picture.rgba());
            }
        }

        #[test]
        fn jpeg_keeps_the_size(picture in pictures(), quality in any::<u8>()) {
            let bytes = encode(&picture, Format::Jpeg, quality).unwrap();
            prop_assert_eq!(decode(&bytes).unwrap().size(), picture.size());
        }

        #[test]
        fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
            let _ = decode(&bytes);
        }
    }

    #[test]
    fn a_recording_moves_without_replacing_anything() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("recording.mp4");
        for expected in ["take.mp4", "take 2.mp4"] {
            fs::write(&from, expected).unwrap();
            let path = move_new(&from, folder.path(), "take").unwrap();
            assert_eq!(path, folder.path().join(expected));
            assert_eq!(fs::read_to_string(path).unwrap(), expected);
            assert!(!from.exists());
        }
        // The recording is gone, so nothing may be left behind under the new name.
        assert!(move_new(&from, folder.path(), "take").is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);

        fs::write(&from, "new").unwrap();
        let chosen = folder.path().join("take.mp4");
        move_to(&from, &chosen).unwrap();
        assert_eq!(fs::read_to_string(&chosen).unwrap(), "new");
        fs::write(&from, "kept").unwrap();
        assert!(move_to(&from, &folder.path().join("missing/take.mp4")).is_err());
        assert_eq!(fs::read_to_string(&from).unwrap(), "kept");
    }

    #[test]
    fn only_a_finished_video_counts_as_complete() {
        let part =
            |size: u32, name: &[u8; 4], more: &[u8]| [&size.to_be_bytes()[..], name, more].concat();
        let complete = |parts: &[Vec<u8>]| is_complete_video(&mut Cursor::new(parts.concat()));
        let start = part(12, b"ftyp", b"mp42");
        let long = part(1, b"mdat", &[&18u64.to_be_bytes()[..], b"xy"].concat());
        assert!(complete(&[start.clone(), part(8, b"moov", b"")]));
        assert!(complete(&[
            start.clone(),
            long.clone(),
            part(8, b"moov", b"")
        ]));
        assert!(!complete(&[]));
        assert!(!complete(&[start.clone(), long]));
        assert!(!complete(&[start.clone(), part(0, b"mdat", b"moovmoov")]));
        assert!(!complete(&[start, part(3, b"mdat", b"")]));
        let huge = part(1, b"mdat", &u64::MAX.to_be_bytes());
        assert!(!complete(&[huge.clone(), huge]));
    }

    #[test]
    fn other_formats_are_refused_with_a_reason() {
        assert!(
            decode(b"GIF89a....")
                .unwrap_err()
                .contains("PNG, JPEG and WebP")
        );
        assert!(decode(b"").is_err());
    }

    #[test]
    fn a_damaged_picture_gets_a_plain_reason() {
        let damaged = "The file is damaged or not a complete picture.";
        let junk = b"\x89PNG\r\n\x1a\nthis is not a picture at all";
        assert_eq!(decode(junk).unwrap_err(), damaged);
        let rgba = (0..64 * 64 * 4).map(|n| (n * 7 % 251) as u8).collect();
        let picture = Picture::new(64, 64, rgba).unwrap();
        for format in Format::ALL {
            let bytes = encode(&picture, format, 90).unwrap();
            for length in [16, 40, bytes.len() / 2] {
                // JPEG shows the part that is there, as other apps do.
                if let Err(reason) = decode(&bytes[..length]) {
                    assert_eq!(reason, damaged, "{format:?}, {length} bytes");
                } else {
                    assert_eq!(format, Format::Jpeg);
                }
            }
        }
    }

    #[test]
    fn a_picture_too_large_for_webp_gets_a_plain_reason() {
        let wide = Picture::new(16_385, 1, vec![255; 16_385 * 4]).unwrap();
        let reason = encode(&wide, Format::WebP, 0).unwrap_err();
        assert!(reason.contains("too large for this format"), "{reason}");
    }

    #[test]
    fn file_errors_have_no_numbers() {
        let folder = tempfile::tempdir().unwrap();
        let missing = open(&folder.path().join("none.png")).unwrap_err();
        assert_eq!(missing, "The file or folder does not exist.");
        for number in 1..100 {
            let text = reason(&io::Error::from_raw_os_error(number));
            assert!(!text.contains("os error"), "{text}");
        }
        assert_eq!(open(folder.path()).unwrap_err(), "This is not a file.");
    }

    #[test]
    fn a_huge_picture_is_refused_before_it_is_read() {
        // A valid PNG header that claims 30000 x 30000 pixels.
        let dot = Picture::new(1, 1, vec![0; 4]).unwrap();
        let mut bytes = encode(&dot, Format::Png, 0).unwrap();
        bytes[16..20].copy_from_slice(&30_000u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&30_000u32.to_be_bytes());
        // The header has to be valid, or this would only test the checksum.
        let sum = crc(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&sum.to_be_bytes());
        let reason = decode(&bytes).unwrap_err();
        assert!(reason.contains("too large"), "{reason}");
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
            })
        })
    }

    #[test]
    fn a_gray_picture_can_have_a_profile() {
        use image::codecs::png::PngEncoder;
        // Light itself, without the curve that screens expect.
        let profile = moxcms::ColorProfile::new_gray_with_gamma(1.0);
        let mut bytes = Vec::new();
        let mut encoder = PngEncoder::new(&mut bytes);
        encoder.set_icc_profile(profile.encode().unwrap()).unwrap();
        encoder
            .write_image(&[0, 55, 128, 255], 4, 1, ExtendedColorType::L8)
            .unwrap();
        let picture = decode(&bytes).unwrap();
        for (pixel, wanted) in picture
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .zip([0u8, 128, 188, 255])
        {
            assert!(
                pixel[..3].iter().all(|part| part.abs_diff(wanted) <= 2),
                "{pixel:?}"
            );
            assert_eq!(pixel[3], 255);
        }
    }

    #[test]
    fn a_huge_color_profile_is_not_unpacked() {
        use image::codecs::png::PngEncoder;
        let mut bytes = Vec::new();
        let mut encoder = PngEncoder::new(&mut bytes);
        encoder
            .set_icc_profile(vec![0; 2 * MAX_EXTRA_BYTES as usize])
            .unwrap();
        encoder
            .write_image(&[1, 2, 3, 255], 1, 1, ExtendedColorType::Rgba8)
            .unwrap();
        assert!(bytes.len() < 100_000);
        let mut decoder = image::codecs::png::PngDecoder::with_limits(Cursor::new(&bytes), {
            let mut limits = Limits::default();
            limits.max_alloc = Some(MAX_EXTRA_BYTES);
            limits
        });
        let unpacked = decoder.as_mut().ok().and_then(|d| d.icc_profile().ok()?);
        assert_eq!(unpacked.map(|profile| profile.len()), None);
        // Without the profile the picture is still fine, or refused with a reason.
        if let Ok(picture) = decode(&bytes) {
            assert_eq!(picture.rgba(), [1, 2, 3, 255]);
        }
    }

    #[test]
    fn saving_never_replaces_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let first = save_new(folder.path(), "shot", Format::Png, b"one").unwrap();
        let second = save_new(folder.path(), "shot", Format::Png, b"two").unwrap();
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(second.file_name().unwrap(), "shot 2.png");
        assert_eq!(fs::read(&second).unwrap(), b"two");
    }

    #[test]
    fn saving_into_a_missing_folder_gives_a_reason() {
        let folder = tempfile::tempdir().unwrap();
        assert!(save_new(&folder.path().join("gone"), "shot", Format::Png, b"").is_err());
        assert!(replace(&folder.path().join("gone/file"), b"").is_err());
    }

    #[test]
    fn replacing_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        replace(&path, b"one").unwrap();
        replace(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn names_hold_the_date_and_time() {
        let time = LocalTime {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        assert_eq!(name_for(time), "boomrust 2026-01-02 at 03.04.05");
    }
}
