//! The SHA-256 of a file, and whether it is the one that a web page names.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};

use sha2::{Digest, Sha256};

use super::files;

/// How far it is, for a window that waits.
#[derive(Default)]
pub struct Progress {
    pub read: AtomicU64,
    /// Another file was chosen, so nobody waits for this one.
    pub is_over: AtomicBool,
}

/// As people know it: 64 small letters and digits.
pub fn sha256(from: &mut impl Read, progress: &Progress) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 << 10];
    loop {
        if progress.is_over.load(Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                hash.update(&buffer[..count]);
                progress.read.fetch_add(count as u64, Relaxed);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let sum = hash.finalize();
    Ok(sum.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn of_file(path: &Path, progress: &Progress) -> Result<String, String> {
    let sum = File::open(path).and_then(|mut file| sha256(&mut file, progress));
    sum.map_err(|error| files::reason(&error))
}

/// The size, or why there is nothing to read. A pipe or a device would never end.
pub fn size(path: &Path) -> Result<u64, String> {
    let about = std::fs::metadata(path).map_err(|error| files::reason(&error))?;
    if !about.is_file() {
        return Err("This is not a file.".into());
    }
    Ok(about.len())
}

/// Finds the SHA-256 in what was pasted: alone, with words around it, or in a list for several files.
/// `None` if there is only space.
pub fn expected(text: &str, name: &str) -> Option<Result<String, String>> {
    if text.trim().is_empty() {
        return None;
    }
    // In "sha256:12ab…" and "SHA256=12ab…", the letters before are not part of it.
    let is_hex = |part: &&str| part.bytes().all(|b| b.is_ascii_hexdigit());
    let words = |length: usize| {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(is_hex)
            .filter(move |word| word.len() == length)
    };
    let mut sums: Vec<&str> = Vec::new();
    for word in words(64) {
        if !sums.iter().any(|old| old.eq_ignore_ascii_case(word)) {
            sums.push(word);
        }
    }
    let wrong = |reason: &str| Some(Err(reason.to_owned()));
    let sum = match sums[..] {
        [sum] => sum,
        [] => {
            let other = [(32, "MD5"), (40, "SHA-1"), (128, "SHA-512")];
            let other = other
                .iter()
                .find(|(length, _)| words(*length).next().is_some());
            return match other {
                Some((_, kind)) => wrong(&format!("This is {kind}. Look for SHA-256 on the page.")),
                None => wrong("This is not a SHA-256. It has 64 digits and letters from a to f."),
            };
        }
        _ => match for_file(text, &sums, name) {
            Some(sum) => sum,
            None => {
                return wrong(
                    "These are for several files, and none has this name. Paste only one.",
                );
            }
        },
    };
    Some(Ok(sum.to_ascii_lowercase()))
}

/// In lists, the name follows its sum, maybe with a star, or stands before it in brackets.
fn for_file<'a>(text: &str, sums: &[&'a str], name: &str) -> Option<&'a str> {
    let place = |sum: &str| text.find(sum);
    let mut found = None;
    for (at, sum) in sums.iter().enumerate() {
        let start = place(sum)?;
        let end = start + sum.len();
        let next = sums.get(at + 1).and_then(|sum| place(sum));
        let before = match at.checked_sub(1) {
            Some(before) => place(sums[before])? + sum.len(),
            None => 0,
        };
        let after = text[end..next.unwrap_or(text.len())].trim();
        let after = after.strip_prefix('*').unwrap_or(after);
        let in_brackets = text[before..start]
            .trim_end()
            .strip_suffix('=')
            .is_some_and(|text| text.trim_end().ends_with(&format!("({name})")));
        if after == name || after.strip_prefix("./") == Some(name) || in_brackets {
            // The same name twice, with different sums.
            if found.is_some() {
                return None;
            }
            found = Some(*sum);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn find(text: &str) -> Option<Result<String, String>> {
        expected(text, "a file.iso")
    }

    #[test]
    fn a_file_has_its_sum() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("abc");
        std::fs::write(&path, "abc").unwrap();
        let progress = Progress::default();
        assert_eq!(size(&path), Ok(3));
        assert_eq!(of_file(&path, &progress).as_deref(), Ok(ABC));
        assert_eq!(progress.read.load(Relaxed), 3);
        assert_eq!(sha256(&mut io::empty(), &progress).unwrap(), EMPTY);
        progress.is_over.store(true, Relaxed);
        assert!(of_file(&path, &progress).is_err());
        assert_eq!(size(folder.path()), Err("This is not a file.".into()));
        assert!(size(&folder.path().join("none")).is_err());
    }

    #[test]
    fn a_sum_is_found_in_what_pages_write() {
        for text in [
            ABC.to_owned(),
            format!("  {}\n", ABC.to_uppercase()),
            format!("SHA256: {ABC}"),
            format!("sha256:{ABC}"),
            format!("SHA-256={ABC}."),
            format!("{ABC}  another.iso"),
            format!("{ABC} {}", ABC.to_uppercase()),
            // Lists, also with their lines joined as in a field with only one.
            format!("{EMPTY}  b.iso\n{ABC}  a file.iso\n"),
            format!("{ABC} *a file.iso {EMPTY} *b.iso"),
            format!("{EMPTY}  ./b.iso {ABC}  ./a file.iso"),
            format!("SHA256 (b.iso) = {EMPTY}\nSHA256 (a file.iso) = {ABC}"),
        ] {
            assert_eq!(find(&text), Some(Ok(ABC.into())), "{text}");
        }
    }

    #[test]
    fn what_is_no_sum_says_why() {
        assert_eq!(find(" \n"), None);
        for (text, reason) in [
            ("hello".to_owned(), "not a SHA-256"),
            (ABC[1..].to_owned(), "not a SHA-256"),
            (format!("{ABC}0"), "not a SHA-256"),
            (ABC[..32].to_owned(), "MD5"),
            (ABC[..40].to_owned(), "SHA-1"),
            (format!("{ABC}{ABC}"), "SHA-512"),
            (format!("{ABC}  b.iso {EMPTY}  c.iso"), "several"),
            // Which one is right?
            (format!("{ABC}  a file.iso {EMPTY}  a file.iso"), "several"),
            // Only the end of a name.
            (format!("{ABC}  not a file.iso {EMPTY}  c.iso"), "several"),
        ] {
            let said = find(&text).unwrap().unwrap_err();
            assert!(said.contains(reason), "{text}: {said}");
        }
    }

    proptest! {
        #[test]
        fn any_text_is_read(text in "[ -~é\n]{0,80}", sum in "[0-9a-f]{64}", name in "[a-z() *]{0,9}") {
            let _ = expected(&format!("{text}{sum}{text} {ABC} {text}"), &name);
            prop_assert_eq!(expected(&format!("{sum} {name}"), &name), Some(Ok(sum)));
        }
    }
}
