//! Moves a file to the Trash, where the user can get it back.

use std::path::Path;

use objc2_foundation::{NSFileManager, NSString, NSURL};

pub fn move_there(path: &Path) -> Result<(), String> {
    let path = path.to_str().ok_or("Its name is not readable.")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| error.localizedDescription().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only there, because the file really lands in the Trash.
    #[test]
    fn a_file_goes_to_the_trash() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("boomrust test, old.txt");
        std::fs::write(&path, "test").unwrap();
        move_there(&path).unwrap();
        assert!(!path.exists());
        assert!(move_there(&path).is_err(), "it is gone already");
    }
}
