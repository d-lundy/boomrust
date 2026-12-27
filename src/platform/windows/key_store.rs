//! Keeps the key of a saved clipboard history in a small file that Windows encrypts for this user of this
//! computer (data protection). Nobody else can open it, also not with the disk in another computer.

use std::{fs, io::ErrorKind, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    },
    core::PCWSTR,
};

use super::system::reason;
use crate::{
    core::{files, vault::Key},
    platform::history,
};

/// It has no ending, so that `vault` leaves it alone.
fn file() -> PathBuf {
    history::folder().join("key")
}

/// Why nothing can be saved here at all.
pub fn problem() -> Option<&'static str> {
    None
}

pub fn load() -> Result<Option<Key>, String> {
    let bytes = match fs::read(file()) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(files::reason(&error)),
    };
    let key = change(&bytes, false)?;
    Ok(Key::read(&mut key.as_slice()))
}

pub fn save(key: &Key) -> Result<(), String> {
    files::replace(&file(), &change(key.bytes(), true)?)
}

pub fn forget() {
    let _ = fs::remove_file(file());
}

fn change(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    const QUIET: u32 = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: Windows only reads `input`. It makes a new block for `output`, which is copied and freed.
    unsafe {
        if protect {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, QUIET, &mut output)
        } else {
            CryptUnprotectData(&input, None, None, None, None, QUIET, &mut output)
        }
        .map_err(|error| reason(&error))?;
        if output.pbData.is_null() {
            return Err("Windows gave no key.".into());
        }
        let block = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copy = block.to_vec();
        block.fill(0);
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_protects_a_key() {
        let key = Key::new().unwrap();
        let mut file = change(key.bytes(), true).unwrap();
        assert!(!file.windows(8).any(|part| part == &key.bytes()[..8]));
        assert_eq!(change(&file, false).unwrap(), key.bytes());
        let middle = file.len() / 2;
        file[middle] ^= 1;
        assert!(change(&file, false).is_err());
    }
}
