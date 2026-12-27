//! The clipboard history on the disk: its pictures, and the list itself if the user wants to keep it.
//! Nobody can read them without the key. It is only in the memory of boomrust's own processes, and for
//! a list that is kept, in the system's store for secrets.

use std::{
    fs,
    hash::{DefaultHasher, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadInOut, Payload},
};

use super::{
    files::{self, Format},
    history::{self, Content, Entry, Kept, LARGEST_PICTURE, MOST_MEMORY},
    picture::Picture,
};

const NONCE: usize = 24;
const TAG: usize = 16;
/// The longer side of a preview, in pixels.
pub const PREVIEW: u32 = 256;

/// It has no `Debug`, so that it can't get into a log by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; Key::LENGTH]);

impl Key {
    pub const LENGTH: usize = 32;

    pub fn new() -> Result<Self, String> {
        let mut key = [0; Self::LENGTH];
        getrandom::fill(&mut key).map_err(|error| format!("There is no random key: {error}"))?;
        Ok(Self(key))
    }

    pub fn bytes(&self) -> &[u8; Self::LENGTH] {
        &self.0
    }

    /// `None` if there are too few bytes. There is never a key that is only partly read.
    pub fn read(from: &mut impl Read) -> Option<Self> {
        let mut key = Vec::with_capacity(Self::LENGTH);
        let mut from = from.take(Self::LENGTH as u64);
        from.read_to_end(&mut key).ok()?;
        key.try_into().ok().map(Self)
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&self.0.into())
    }
}

/// What a file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Picture,
    Preview,
    /// All entries. There is one, with the number 0.
    List,
}

impl Part {
    fn ending(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Picture => "picture",
            Self::Preview => "preview",
        }
    }
}

pub fn path(folder: &Path, id: u64, part: Part) -> PathBuf {
    folder.join(format!("{id}.{}", part.ending()))
}

/// The name belongs to what is protected, so files can't be exchanged with each other.
fn name(id: u64, part: Part) -> String {
    format!("{id}.{}", part.ending())
}

pub fn seal(key: &Key, id: u64, part: Part, bytes: &[u8]) -> Result<Vec<u8>, String> {
    seal_with(key, id, part, bytes.len(), |file| file.extend(bytes))
}

/// `write` adds what to encrypt, about `room` bytes. It is encrypted where it is, so that it needs its
/// memory only once.
fn seal_with(
    key: &Key,
    id: u64,
    part: Part,
    room: usize,
    write: impl FnOnce(&mut Vec<u8>),
) -> Result<Vec<u8>, String> {
    let failed = || "The clipboard history could not be encrypted.".to_string();
    let mut file = Vec::with_capacity(NONCE + room + TAG);
    file.resize(NONCE, 0);
    getrandom::fill(&mut file).map_err(|_| failed())?;
    write(&mut file);
    let (nonce, bytes) = file.split_first_chunk_mut::<NONCE>().ok_or_else(failed)?;
    let nonce = XNonce::from(*nonce);
    let name = name(id, part);
    let tag = key
        .cipher()
        .encrypt_inout_detached(&nonce, name.as_bytes(), bytes.into());
    file.extend(tag.map_err(|_| failed())?);
    Ok(file)
}

/// `None` with another key, for another file, or if a single bit is different.
pub fn open(key: &Key, id: u64, part: Part, file: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = file.split_first_chunk::<NONCE>()?;
    let name = name(id, part);
    let payload = Payload {
        msg: sealed,
        aad: name.as_bytes(),
    };
    key.cipher().decrypt(&XNonce::from(*nonce), payload).ok()
}

/// Saves a picture and its preview. `None` if it is too large to be kept.
pub fn keep(key: &Key, folder: &Path, id: u64, picture: &Picture) -> Result<Option<Kept>, String> {
    let whole = files::encode(picture, Format::Png, 0)?;
    if whole.len() as u64 > LARGEST_PICTURE {
        return Ok(None);
    }
    let (width, height) = picture.size();
    let preview = files::encode(&smaller(picture), Format::Png, 0)?;
    let mut size = 0;
    for (part, bytes) in [(Part::Picture, whole), (Part::Preview, preview)] {
        let sealed = seal(key, id, part, &bytes)?;
        size += sealed.len() as u64;
        if let Err(error) = fs::write(path(folder, id, part), sealed) {
            remove(folder, id);
            return Err(files::reason(&error));
        }
    }
    // With the key, the mark says nothing about the picture to others.
    let mut mark = DefaultHasher::new();
    mark.write(&key.0);
    mark.write(picture.rgba());
    Ok(Some(Kept {
        width,
        height,
        size,
        mark: mark.finish(),
    }))
}

/// The bytes of a PNG.
pub fn load(key: &Key, folder: &Path, id: u64, part: Part) -> Option<Vec<u8>> {
    let file = fs::File::open(path(folder, id, part)).ok()?;
    let mut bytes = Vec::new();
    file.take(LARGEST_PICTURE + 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    open(key, id, part, &bytes)
}

/// The list as a file, which `replace` in `files` can write.
pub fn seal_list(key: &Key, entries: &[Entry]) -> Result<Vec<u8>, String> {
    let texts = entries.iter().map(|entry| match &entry.content {
        Content::Text(text, _) => text.len(),
        Content::Picture(_) => 0,
    });
    let room = texts.sum::<usize>() + entries.len() * 64;
    // Writing to memory can't fail.
    seal_with(key, 0, Part::List, room, |file| {
        let _ = history::write(file, entries);
    })
}

pub fn list_path(folder: &Path) -> PathBuf {
    path(folder, 0, Part::List)
}

/// The saved entries. `None` if the file can't be read or is damaged. Files that belong to no entry are
/// deleted, and entries without their file are left out.
pub fn load_list(key: &Key, folder: &Path) -> Option<Vec<Entry>> {
    const LONGEST: u64 = 4 * MOST_MEMORY as u64;
    let file = fs::File::open(list_path(folder)).ok()?;
    let mut bytes = Vec::new();
    file.take(LONGEST).read_to_end(&mut bytes).ok()?;
    let list = open(key, 0, Part::List, &bytes)?;
    let mut entries = history::read(&mut list.as_slice())?;
    let parts = [Part::Picture, Part::Preview];
    entries.retain(|entry| match entry.content {
        Content::Text(..) => true,
        Content::Picture(_) => parts
            .iter()
            .all(|part| path(folder, entry.id, *part).exists()),
    });
    let pictures = entries
        .iter()
        .filter(|entry| matches!(entry.content, Content::Picture(_)));
    let mut known: Vec<PathBuf> = pictures
        .flat_map(|entry| parts.map(|part| path(folder, entry.id, part)))
        .collect();
    known.push(list_path(folder));
    for file in fs::read_dir(folder).ok()?.flatten() {
        // The system's store for secrets may have its own file here.
        let is_ours = file.path().extension().is_some();
        if is_ours && !known.contains(&file.path()) {
            let _ = fs::remove_file(file.path());
        }
    }
    Some(entries)
}

pub fn remove(folder: &Path, id: u64) {
    for part in [Part::Picture, Part::Preview] {
        // Without the key, nobody can read what might be left.
        let _ = fs::remove_file(path(folder, id, part));
    }
}

/// Averages squares of pixels until the picture is small enough.
fn smaller(picture: &Picture) -> Picture {
    let (width, height) = picture.size();
    let step = width.max(height).div_ceil(PREVIEW).max(1);
    if step == 1 {
        return picture.clone();
    }
    let (new_width, new_height) = (width.div_ceil(step), height.div_ceil(step));
    let (row, step) = (width as usize * 4, step as usize);
    let rgba = picture.rgba();
    let mut small = Vec::with_capacity((new_width * new_height * 4) as usize);
    for top in (0..height as usize).step_by(step) {
        for left in (0..width as usize).step_by(step) {
            let mut sum = [0u64; 4];
            for y in top..(top + step).min(height as usize) {
                let right = (left + step).min(width as usize);
                for pixel in rgba[y * row..][left * 4..right * 4].as_chunks::<4>().0 {
                    let alpha = u64::from(pixel[3]);
                    for (sum, value) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += u64::from(*value) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = (step.min(height as usize - top) * step.min(width as usize - left)) as u64;
            let alpha = sum[3].max(1);
            small.extend([sum[0] / alpha, sum[1] / alpha, sum[2] / alpha].map(|value| value as u8));
            small.push((sum[3] / count) as u8);
        }
    }
    Picture::new(new_width, new_height, small).unwrap_or_else(|_| picture.clone())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn gray(width: u32, height: u32) -> Picture {
        let rgba = (0..width * height).flat_map(|n| [n as u8, 9, 9, 255]);
        Picture::new(width, height, rgba.collect()).unwrap()
    }

    #[test]
    fn a_key_is_read_whole_or_not_at_all() {
        let key = Key::new().unwrap();
        let mut bytes = key.bytes().to_vec();
        bytes.push(7);
        let mut rest = bytes.as_slice();
        assert!(Key::read(&mut rest) == Some(key));
        assert_eq!(rest, [7], "what follows is left alone");
        for length in [0, 1, Key::LENGTH - 1] {
            assert!(Key::read(&mut &bytes[..length]).is_none());
        }
    }

    #[test]
    fn a_picture_comes_back_only_with_its_key() {
        let folder = tempfile::tempdir().unwrap();
        let key = Key::new().unwrap();
        let picture = gray(600, 3);
        let kept = keep(&key, folder.path(), 4, &picture).unwrap().unwrap();
        assert_eq!((kept.width, kept.height), (600, 3));
        let whole = load(&key, folder.path(), 4, Part::Picture).unwrap();
        assert_eq!(files::decode(&whole).unwrap().rgba(), picture.rgba());
        let small = load(&key, folder.path(), 4, Part::Preview).unwrap();
        assert_eq!(files::decode(&small).unwrap().size(), (200, 1));

        let mut size = 0;
        for part in [Part::Picture, Part::Preview] {
            let file = fs::read(path(folder.path(), 4, part)).unwrap();
            size += file.len() as u64;
            // Nothing says what is in it.
            assert!(!file.windows(4).any(|bytes| bytes == b"IHDR"));
            assert!(!file.windows(4).any(|bytes| bytes == b"\x89PNG"));
        }
        assert_eq!(kept.size, size);
        let other = Key::new().unwrap();
        assert_eq!(load(&other, folder.path(), 4, Part::Picture), None);
        let again = keep(&key, folder.path(), 5, &picture).unwrap().unwrap();
        assert_eq!(kept.mark, again.mark);
        let elsewhere = keep(&other, folder.path(), 6, &picture).unwrap().unwrap();
        assert_ne!(kept.mark, elsewhere.mark);

        // One file in the place of another.
        fs::rename(
            path(folder.path(), 5, Part::Picture),
            path(folder.path(), 4, Part::Picture),
        )
        .unwrap();
        assert_eq!(load(&key, folder.path(), 4, Part::Picture), None);
        remove(folder.path(), 4);
        assert!(!path(folder.path(), 4, Part::Preview).exists());
    }

    #[test]
    fn a_saved_list_comes_back_only_with_its_key() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let key = Key::new().unwrap();
        let text = |id, text: &str| Entry {
            id,
            time: 9,
            is_pinned: id == 1,
            content: Content::Text(text.into(), None),
        };
        let picture = |id| Entry {
            content: Content::Picture(keep(&key, folder, id, &gray(9, 9)).unwrap().unwrap()),
            ..text(id, "")
        };
        let entries = [text(1, "a secret plan"), picture(2), picture(3)];
        let file = seal_list(&key, &entries).unwrap();
        assert!(!file.windows(6).any(|bytes| bytes == b"secret"));
        files::replace(&list_path(folder), &file).unwrap();
        assert_eq!(load_list(&key, folder).as_deref(), Some(&entries[..]));

        // A crash can leave files without an entry, and entries without a file.
        remove(folder, 3);
        keep(&key, folder, 4, &gray(9, 9)).unwrap();
        fs::write(folder.join("key"), "x").unwrap();
        assert_eq!(load_list(&key, folder).as_deref(), Some(&entries[..2]));
        assert!(!path(folder, 4, Part::Picture).exists());
        assert!(path(folder, 2, Part::Preview).exists() && folder.join("key").exists());

        assert_eq!(load_list(&Key::new().unwrap(), folder), None);
        fs::write(list_path(folder), &file[1..]).unwrap();
        assert_eq!(load_list(&key, folder), None);
    }

    #[test]
    fn a_preview_mixes_colors_and_leaves_out_what_is_clear() {
        let mut rgba = vec![0; 512 * 2 * 4];
        rgba[..4].copy_from_slice(&[200, 100, 50, 255]);
        let small = smaller(&Picture::new(512, 2, rgba).unwrap());
        assert_eq!(small.size(), (256, 1));
        assert_eq!(small.rgba()[..8], [200, 100, 50, 63, 0, 0, 0, 0]);
    }

    proptest! {
        #[test]
        fn a_changed_file_is_never_opened(
            bytes in prop::collection::vec(any::<u8>(), 0..99),
            at in any::<prop::sample::Index>(),
            bit in 0u8..8,
        ) {
            let key = Key::new().unwrap();
            let mut file = seal(&key, 1, Part::Preview, &bytes).unwrap();
            prop_assert_eq!(open(&key, 1, Part::Preview, &file), Some(bytes));
            prop_assert_eq!(open(&key, 1, Part::Picture, &file), None);
            let at = at.index(file.len());
            file[at] ^= 1 << bit;
            prop_assert_eq!(open(&key, 1, Part::Preview, &file), None);
            file.truncate(at);
            prop_assert_eq!(open(&key, 1, Part::Preview, &file), None);
        }
    }
}
