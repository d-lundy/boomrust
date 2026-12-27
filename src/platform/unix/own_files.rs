//! boomrust's own files, and programs it starts for the user.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
};

use super::system::{SHELL, data_folder, settings_folder};
use crate::core::{
    command,
    files::{self, LocalTime},
    settings::SettingsFile,
};

pub fn settings_file() -> SettingsFile {
    SettingsFile::new(settings_folder().join("settings.toml"))
}

/// Where the areas are that were selected last.
pub fn last_areas_file() -> PathBuf {
    data_folder().join("last-areas.txt")
}

/// Holds the path of the file that was saved last.
pub fn last_saved_file() -> PathBuf {
    data_folder().join("last-saved.txt")
}

pub fn write_path(file: &Path, path: &Path) -> Result<(), String> {
    files::replace(file, path.as_os_str().as_bytes())
}

/// Ignores anything that is not a full path. The file it names may be gone.
pub fn read_path(file: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(OsString::from_vec(fs::read(file).ok()?));
    path.is_absolute().then_some(path)
}

pub fn log_file() -> PathBuf {
    data_folder().join("boomrust.log")
}

/// Where the command line reaches the running copy.
pub fn request_socket() -> PathBuf {
    data_folder().join("requests")
}

/// Where a recording is while it runs, and until the user has saved it.
pub fn recording_file() -> PathBuf {
    data_folder().join("recording.mp4")
}

/// Holds what the desktop wants to see before it lets boomrust record a display without a question.
#[cfg(target_os = "linux")]
pub fn recording_answers_file() -> PathBuf {
    data_folder().join("recording-answers.txt")
}

/// Starts this program again to do what the line asks.
pub fn start_program(request: &str) -> Result<(), String> {
    std::env::current_exe()
        .and_then(|program| Command::new(program).args(["--request", request]).spawn())
        .map(|_| ())
        .map_err(|error| files::reason(&error))
}

/// Held for as long as the menu bar icon is there.
pub struct OnlyCopy {
    _lock: File,
}

/// Returns `None` if boomrust is already running. With `wait`, waits for it to quit first.
pub fn become_only_copy(wait: bool) -> Result<Option<OnlyCopy>, String> {
    let folder = data_folder();
    for folder in [&folder, &settings_folder()] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
            .map_err(|error| files::reason(&error))?;
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(folder.join("running.lock"))
        .map_err(|error| files::reason(&error))?;
    if wait {
        lock.lock().map_err(|error| files::reason(&error))?;
    } else {
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(files::reason(&error)),
        }
    }
    Ok(Some(OnlyCopy { _lock: lock }))
}

pub fn local_time() -> LocalTime {
    // SAFETY: both calls only write to the values passed in, and all-zero is a valid `tm`.
    let time = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut time);
        time
    };
    LocalTime {
        year: time.tm_year + 1900,
        month: (time.tm_mon + 1) as u8,
        day: time.tm_mday as u8,
        hour: time.tm_hour as u8,
        minute: time.tm_min as u8,
        second: time.tm_sec as u8,
    }
}

/// Runs the user's own command with the path of a picture as `$1`, and returns what it
/// printed. It can take as long as it wants, so call this on a thread of its own.
pub fn run_user_command(command: &str, picture: &Path) -> Result<String, String> {
    let [shell, options @ ..] = SHELL;
    let mut child = Command::new(shell)
        .args(options)
        .args([command, "boomrust"])
        .arg(picture)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| files::reason(&error))?;
    let errors = child
        .stderr
        .take()
        .map(|from| thread::spawn(|| some_text(from)));
    let output = child.stdout.take().map(some_text).unwrap_or_default();
    let errors = errors
        .and_then(|errors| errors.join().ok())
        .unwrap_or_default();
    let status = child.wait().map_err(|error| files::reason(&error))?;
    if status.success() {
        return Ok(output);
    }
    let said = if errors.trim().is_empty() {
        output
    } else {
        errors
    };
    Err(format!(
        "It ended with {status}.\n\n{}",
        command::reason(&said)
    ))
}

/// Keeps the beginning, and reads the rest so that the command does not get stuck.
fn some_text(mut from: impl Read) -> String {
    let mut kept = Vec::new();
    let _ = from.by_ref().take(64 * 1024).read_to_end(&mut kept);
    let _ = io::copy(&mut from, &mut io::sink());
    String::from_utf8_lossy(&kept).into_owned()
}

/// A file that is gone once this is dropped.
pub struct TemporaryFile {
    folder: PathBuf,
    pub path: PathBuf,
}

impl TemporaryFile {
    /// Only the user can read it.
    pub fn new(name: &str, bytes: &[u8]) -> Result<Self, String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("boomrust-{}-{number}", process::id()));
        let failed = |error: io::Error| files::reason(&error);
        // Fails if someone else has already made a folder with this name.
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .map_err(failed)?;
        let file = Self {
            path: folder.join(name),
            folder,
        };
        fs::write(&file.path, bytes).map_err(failed)?;
        Ok(file)
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        // Stays if the command put something else there.
        let _ = fs::remove_dir(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_saved_file_is_known_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("last-saved.txt");
        assert_eq!(read_path(&file), None);
        // The file may be gone by then, and names can hold almost anything.
        for name in ["/gone/a.png", "/a b/\u{e9}\n\"'.mp4"] {
            write_path(&file, Path::new(name)).unwrap();
            assert_eq!(read_path(&file), Some(name.into()));
        }
        for broken in [&b""[..], b"a.png", b"\xff\xfe"] {
            fs::write(&file, broken).unwrap();
            assert_eq!(read_path(&file), None);
        }
    }

    #[test]
    fn a_command_gets_the_path_and_its_output_comes_back() {
        // A quote in the name must not end the argument.
        let file = TemporaryFile::new("a \"b' $c.png", b"picture").unwrap();
        let path = file.path.clone();
        let output = run_user_command("cat \"$1\"; echo; echo \"$1\"", &path).unwrap();
        assert_eq!(output, format!("picture\n{}\n", path.display()));
        let reason = run_user_command("echo no >&2; exit 3", &path).unwrap_err();
        assert!(reason.contains('3') && reason.ends_with("no"), "{reason}");
        // More output than a pipe holds.
        let output = run_user_command("yes | head -c 300000", &path).unwrap();
        assert_eq!(output.len(), 64 * 1024);
        drop(file);
        assert!(!path.exists() && !path.parent().unwrap().exists());
    }
}
