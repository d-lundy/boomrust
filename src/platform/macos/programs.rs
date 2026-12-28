//! The programs on this Mac, and starting one.

use std::path::{Path, PathBuf};

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSFileManager, NSString, NSURL};

use crate::core::search::{self, Program};

const FINDER: &str = "/System/Library/CoreServices/Finder.app";

pub fn list() -> Vec<Program> {
    let own = std::env::home_dir().map(|home| home.join("Applications"));
    let folders = ["/Applications", "/System/Applications"].map(PathBuf::from);
    let mut found = vec![PathBuf::from(FINDER)];
    for folder in folders.into_iter().chain(own) {
        // Some are in a folder of their maker, or in "Utilities".
        look_in(&folder, 1, &mut found);
    }
    search::sorted(found.iter().map(|path| program(path)).collect())
}

fn look_in(folder: &Path, deeper: u32, found: &mut Vec<PathBuf>) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if path.extension().is_some_and(|ending| ending == "app") {
            found.push(path);
        } else if deeper > 0 && path.is_dir() {
            look_in(&path, deeper - 1, found);
        }
    }
}

/// With the name in the user's language, as in the Finder.
fn program(path: &Path) -> Program {
    let place = path.to_string_lossy().into_owned();
    let shown = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(&place));
    let name = shown.to_string();
    Program {
        name: name.strip_suffix(".app").unwrap_or(&name).into(),
        place,
    }
}

/// If it already runs, it comes to the front.
pub fn start(program: &Program) -> Result<(), String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&program.place));
    if NSWorkspace::sharedWorkspace().openURL(&url) {
        Ok(())
    } else {
        Err("macOS could not open it.".into())
    }
}
