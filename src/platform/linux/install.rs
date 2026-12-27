//! On Linux the user gets a new version from its page, because packages belong to the system's own
//! tools.

use std::path::{Path, PathBuf};

use crate::core::update::Version;

pub fn is_possible() -> bool {
    false
}

pub fn prepare(_: &Path, _: Version) -> Result<PathBuf, String> {
    Err("This only works on macOS and Windows.".into())
}

pub fn put_in_place(_: &Path, _: fn()) -> Result<(), String> {
    Err("This only works on macOS and Windows.".into())
}
