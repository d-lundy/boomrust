//! Keeps the key of a saved clipboard history in the user's Keychain. macOS lets only boomrust read it
//! without asking.

use std::{path::PathBuf, ptr::NonNull};

use objc2_core_foundation::{CFBoolean, CFData, CFMutableDictionary, CFRetained, CFString, CFType};
use objc2_security::{
    SecItemAdd, SecItemCopyMatching, SecItemDelete, errSecItemNotFound, errSecSuccess,
    kSecAttrAccount, kSecAttrLabel, kSecAttrService, kSecClass, kSecClassGenericPassword,
    kSecReturnData, kSecValueData,
};

use super::timing;
use crate::core::vault::Key;

const SERVICE: &str = "io.github.d-lundy.boomrust";
const ACCOUNT: &str = "clipboard history";

/// Why nothing can be saved here at all.
pub fn problem() -> Option<&'static str> {
    None
}

/// All of these can wait for the user, if macOS asks for the password of the Keychain.
pub fn load() -> Result<Option<Key>, String> {
    if let Some(file) = test_file() {
        return Ok(Key::read(
            &mut std::fs::read(file).unwrap_or_default().as_slice(),
        ));
    }
    load_from(ACCOUNT)
}

pub fn save(key: &Key) -> Result<(), String> {
    if let Some(file) = test_file() {
        return std::fs::write(file, key.bytes())
            .map_err(|error| crate::core::files::reason(&error));
    }
    save_to(ACCOUNT, key)
}

pub fn forget() {
    if let Some(file) = test_file() {
        let _ = std::fs::remove_file(file);
        return;
    }
    forget_in(ACCOUNT);
}

/// Tests must not change the Keychain of whoever runs them. A release has none of this.
fn test_file() -> Option<PathBuf> {
    timing::for_tests("BOOMRUST_DATA").map(|folder| PathBuf::from(folder).join("test-key"))
}

type Item = CFMutableDictionary<CFString, CFType>;

/// The one item with this name.
fn item(account: &str) -> CFRetained<Item> {
    let item = Item::with_capacity(5);
    // SAFETY: the names are constants of the system.
    unsafe {
        item.set(kSecClass, kSecClassGenericPassword);
        item.set(kSecAttrService, &CFString::from_static_str(SERVICE));
        item.set(kSecAttrAccount, &CFString::from_str(account));
    }
    item
}

fn load_from(account: &str) -> Result<Option<Key>, String> {
    let query = item(account);
    let mut found: *const CFType = std::ptr::null();
    // SAFETY: the names are constants of the system.
    let status = unsafe {
        query.set(kSecReturnData, CFBoolean::new(true));
        SecItemCopyMatching(query.as_opaque(), &mut found)
    };
    if status == errSecItemNotFound {
        return Ok(None);
    }
    check(status)?;
    // SAFETY: the result is a new object that belongs to us, or null.
    let found = NonNull::new(found.cast_mut()).map(|found| unsafe { CFRetained::from_raw(found) });
    let data = found.and_then(|found| found.downcast::<CFData>().ok());
    Ok(data.and_then(|data| Key::read(&mut data.to_vec().as_slice())))
}

fn save_to(account: &str, key: &Key) -> Result<(), String> {
    forget_in(account);
    let new = item(account);
    let label = CFString::from_static_str("boomrust Clipboard History");
    // SAFETY: the names are constants of the system, and nothing asks for the new item.
    let status = unsafe {
        new.set(kSecAttrLabel, &label);
        new.set(kSecValueData, &CFData::from_bytes(key.bytes()));
        SecItemAdd(new.as_opaque(), std::ptr::null_mut())
    };
    check(status)
}

fn forget_in(account: &str) {
    // SAFETY: this only reads the description. If there is no such item, nothing happens.
    unsafe { SecItemDelete(item(account).as_opaque()) };
}

fn check(status: i32) -> Result<(), String> {
    // The user said no, or closed the question.
    const CLOSED: [i32; 2] = [-128, -25293];
    if status == errSecSuccess {
        return Ok(());
    }
    Err(if CLOSED.contains(&status) {
        "The Keychain stayed closed.".into()
    } else {
        format!("The Keychain answered with error {status}.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only on GitHub's computers: it would change the Keychain of whoever runs it.
    #[test]
    fn the_keychain_keeps_a_key() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let account = format!("test {}", std::process::id());
        let [first, second] = [Key::new().unwrap(), Key::new().unwrap()];
        assert!(load_from(&account).unwrap().is_none());
        for key in [first, second] {
            save_to(&account, &key).unwrap();
            assert!(load_from(&account).unwrap() == Some(key));
        }
        forget_in(&account);
        assert!(load_from(&account).unwrap().is_none());
    }
}
