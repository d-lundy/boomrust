//! Puts a downloaded update in the place of this app. By then `core::update` has checked that it is
//! ours.

use std::{
    ffi::{CString, OsStr},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use super::system;
use crate::core::{files, update::Version};

const NOT_AN_APP: &str = "This only works in the installed app.";

fn name(path: &Path) -> Option<CString> {
    CString::new(path.as_os_str().as_bytes()).ok()
}

/// Whether this copy of boomrust can update itself. Else the user gets the new one from its page.
pub fn is_possible() -> bool {
    system::bundle().is_some_and(|app| {
        let folder = app.parent().and_then(name);
        // SAFETY: the path ends with a zero.
        let can_write =
            folder.is_some_and(|folder| unsafe { libc::access(folder.as_ptr(), libc::W_OK) } == 0);
        can_write && !is_read_only(&app)
    })
}

/// macOS runs an app from a read-only place if it was not moved since it was downloaded.
fn is_read_only(path: &Path) -> bool {
    let Some(path) = name(path) else {
        return true;
    };
    // SAFETY: all zeros is a valid value, the path ends with a zero, and `about` can be written.
    unsafe {
        let mut about: libc::statvfs = std::mem::zeroed();
        libc::statvfs(path.as_ptr(), &raw mut about) != 0 || about.f_flag & libc::ST_RDONLY != 0
    }
}

/// Starts a program and returns what it says.
fn ask(program: impl AsRef<OsStr>, words: &[&OsStr]) -> Result<String, String> {
    let output = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| cannot_open(&files::reason(&error)))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        let reason = String::from_utf8_lossy(&output.stderr);
        Err(cannot_open(reason.trim()))
    }
}

fn cannot_open(reason: &str) -> String {
    format!("The update could not be opened: {reason}")
}

/// Copies the app out of the disk image, next to where it goes, and starts it once to see whether
/// it runs here.
pub fn prepare(download: &Path, version: Version) -> Result<PathBuf, String> {
    prepare_for(download, version, &system::bundle().ok_or(NOT_AN_APP)?)
}

/// How often an image is opened again if that failed, and how long to wait before.
const TRIES: usize = 3;
const PAUSE: Duration = Duration::from_secs(1);

fn prepare_for(download: &Path, version: Version, own: &Path) -> Result<PathBuf, String> {
    let failed = |error: io::Error| cannot_open(&files::reason(&error));
    let new = own.with_file_name(format!(".boomrust-{version}.app"));
    if new.exists() {
        fs::remove_dir_all(&new).map_err(failed)?;
    }
    let mount = download.with_extension("image");
    fs::create_dir(&mount).map_err(failed)?;
    let [attach, detach] = [
        [
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ]
        .as_slice(),
        &["detach", "-force"],
    ]
    .map(|words| words.iter().map(OsStr::new).collect::<Vec<_>>());
    let hdiutil =
        |words: &[&OsStr], paths: &[&OsStr]| ask("/usr/bin/hdiutil", &[words, paths].concat());
    let mut opened = hdiutil(&attach, &[mount.as_os_str(), download.as_os_str()]);
    // Right after something else, macOS sometimes says that it can't do this now.
    for _ in 0..TRIES {
        if opened.is_ok() {
            break;
        }
        thread::sleep(PAUSE);
        opened = hdiutil(&attach, &[mount.as_os_str(), download.as_os_str()]);
    }
    opened?;
    let app = mount.join("boomrust.app");
    let copied = ask("/usr/bin/ditto", &[app.as_os_str(), new.as_os_str()]);
    let _ = hdiutil(&detach, &[mount.as_os_str()]);
    let runs = copied.and_then(|_| {
        let program = new.join("Contents/MacOS/boomrust");
        ask(program, &[OsStr::new("--version")])
    });
    let problem = match runs {
        Ok(name) if name == format!("boomrust {version}") => return Ok(new),
        Ok(_) => cannot_open("it is another version than it says."),
        Err(reason) => reason,
    };
    let _ = fs::remove_dir_all(&new);
    Err(problem)
}

/// Changes places with the new app in one step, so there is a whole one at any time.
pub fn put_in_place(ready: &Path, restart: fn()) -> Result<(), String> {
    swap(ready, &system::bundle().ok_or(NOT_AN_APP)?)?;
    restart();
    Ok(())
}

fn swap(new: &Path, own: &Path) -> Result<(), String> {
    let (Some(from), Some(to)) = (name(new), name(own)) else {
        return Err("The app is in a strange place.".into());
    };
    // SAFETY: both paths end with a zero.
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) };
    let error = io::Error::last_os_error();
    // Now it is the old one, or else the new one that nobody needs.
    let _ = fs::remove_dir_all(new);
    match result {
        0 => Ok(()),
        _ => Err(format!(
            "The update could not be put in place: {}",
            files::reason(&error)
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A real disk image with a small app that only knows its version.
    #[test]
    fn an_app_changes_places_with_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let app = |folder: &str, version: &str| {
            let programs = dir.path().join(folder).join("boomrust.app/Contents/MacOS");
            fs::create_dir_all(&programs).unwrap();
            let program = programs.join("boomrust");
            fs::write(&program, format!("#!/bin/sh\necho boomrust {version}\n")).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        };
        app("Applications", "1.0.0");
        app("image", "1.2.0");
        let download = dir.path().join("new.dmg");
        let words = ["create", "-quiet", "-srcfolder"].map(OsStr::new);
        let image = dir.path().join("image");
        let from_to = [image.as_os_str(), download.as_os_str()];
        ask("/usr/bin/hdiutil", &[&words[..], &from_to].concat()).unwrap();

        let own = dir.path().join("Applications/boomrust.app");
        let says = || fs::read_to_string(own.join("Contents/MacOS/boomrust")).unwrap();
        let count = || fs::read_dir(own.parent().unwrap()).unwrap().count();
        // Not what the signed file promised.
        let other = Version::parse("1.3.0").unwrap();
        assert!(prepare_for(&download, other, &own).is_err());
        assert_eq!(count(), 1);
        assert!(says().contains("1.0.0"));

        fs::remove_dir(download.with_extension("image")).unwrap();
        let version = Version::parse("1.2.0").unwrap();
        let new = prepare_for(&download, version, &own).unwrap();
        assert!(says().contains("1.0.0"), "nothing changes yet");
        swap(&new, &own).unwrap();
        assert!(says().contains("1.2.0"));
        assert_eq!(count(), 1, "the old one is gone");
        assert!(swap(&new, &own).is_err() && says().contains("1.2.0"));

        fs::remove_dir(download.with_extension("image")).unwrap();
        fs::write(&download, "not an image").unwrap();
        assert!(prepare_for(&download, version, &own).is_err());
        assert!(count() == 1 && says().contains("1.2.0"));
    }

    #[test]
    fn only_an_installed_app_updates_itself() {
        assert!(!is_possible());
        assert!(is_read_only(Path::new("/System/Applications")));
        assert!(!is_read_only(&std::env::temp_dir()));
    }
}
