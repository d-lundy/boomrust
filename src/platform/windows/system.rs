//! Small questions to the system: folders, the time, Explorer.

use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    thread,
};

use boomdesign::Theme;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Graphics::Gdi::{
            COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
            GetSysColor,
        },
        Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_SYSTEM},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::CreateDirectoryW,
        System::{
            Com::CoTaskMemFree,
            SystemInformation::{GetLocalTime, GetSystemDirectoryW},
            Threading::{CREATE_NO_WINDOW, GetCurrentProcess, OpenProcessToken},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{BOOL, PCWSTR, PWSTR, w},
};

use crate::core::{
    command,
    files::{self, LocalTime},
    settings::SettingsFile,
};

/// What Windows says about an error, without its number.
pub fn reason(error: &windows::core::Error) -> String {
    let text = error.message();
    if text.trim().is_empty() {
        "Windows gave no reason.".into()
    } else {
        text.trim().into()
    }
}

/// For functions of Windows that take text.
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Where boomrust keeps its settings. `BOOMRUST_DATA` replaces it in tests.
pub fn data_folder() -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    let folder = FOLDER.get_or_init(|| match std::env::var_os("BOOMRUST_DATA") {
        Some(folder) => folder.into(),
        None => {
            // SAFETY: Windows returns text that ends with a zero, which is freed after copying it.
            let local = unsafe {
                SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None).map(|path| {
                    let copy = path.to_string();
                    CoTaskMemFree(Some(path.0.cast()));
                    copy
                })
            };
            let local = local.ok().and_then(Result::ok).unwrap_or_default();
            PathBuf::from(local).join("boomrust")
        }
    });
    folder.clone()
}

pub fn settings_file() -> SettingsFile {
    SettingsFile::new(data_folder().join("settings.toml"))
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
    files::replace(file, path.to_string_lossy().as_bytes())
}

/// Ignores anything that is not a full path. The file it names may be gone.
pub fn read_path(file: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(fs::read_to_string(file).ok()?);
    path.is_absolute().then_some(path)
}

pub fn log_file() -> PathBuf {
    data_folder().join("boomrust.log")
}

/// Where a recording is while it runs, and until the user has saved it.
pub fn recording_file() -> PathBuf {
    data_folder().join("recording.mp4")
}

/// The user's name for Windows itself, such as `S-1-5-21-…`.
pub fn user_id() -> Result<String, String> {
    // SAFETY: always valid for this process.
    user_of(unsafe { GetCurrentProcess() })
}

pub fn user_of(process: HANDLE) -> Result<String, String> {
    // Aligned for the structure, and long enough for the longest name.
    let mut info = [0u64; 32];
    let mut length = 0;
    // SAFETY: `info` is as long as it says. The name inside it is valid as long as `info` is, and
    // the text is freed after copying it.
    let id = unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).and_then(|()| {
            let known = GetTokenInformation(
                token,
                TokenUser,
                Some(info.as_mut_ptr().cast()),
                size_of_val(&info) as u32,
                &mut length,
            );
            let _ = CloseHandle(token);
            known?;
            let user = &*info.as_ptr().cast::<TOKEN_USER>();
            let mut text = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut text)?;
            let copy = text.to_string().unwrap_or_default();
            LocalFree(Some(HLOCAL(text.0.cast())));
            Ok(copy)
        })
    };
    id.map_err(|error| reason(&error))
}

/// Lets only the user open something, and Windows itself.
pub struct Private {
    attributes: SECURITY_ATTRIBUTES,
}

impl Private {
    pub fn new() -> Result<Self, String> {
        let user = user_id()?;
        // Protected, so nothing comes from the folder above. It counts for what is inside too.
        let rules = wide(format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text ends with a zero, and `Drop` frees the result.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(rules.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|error| reason(&error))?;
        Ok(Self {
            attributes: SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            },
        })
    }

    pub fn attributes(&self) -> *const SECURITY_ATTRIBUTES {
        &self.attributes
    }

    /// Fails if something with this name is already there.
    pub fn create_folder(&self, path: &Path) -> io::Result<()> {
        let path = wide(path);
        // SAFETY: the path ends with a zero, and the attributes are valid.
        unsafe { CreateDirectoryW(PCWSTR(path.as_ptr()), Some(self.attributes())) }
            .map_err(|_| io::Error::last_os_error())
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // SAFETY: `new` got it from Windows, and nothing uses it any more.
        unsafe { LocalFree(Some(HLOCAL(self.attributes.lpSecurityDescriptor))) };
    }
}

/// Held for as long as the icon is there.
pub struct OnlyCopy {
    _lock: File,
}

/// Returns `None` if boomrust is already running. With `wait`, waits for it to quit first.
pub fn become_only_copy(wait: bool) -> Result<Option<OnlyCopy>, String> {
    let folder = data_folder();
    let failed = |error: io::Error| files::reason(&error);
    if !folder.is_dir() {
        if let Some(above) = folder.parent() {
            fs::create_dir_all(above).map_err(failed)?;
        }
        Private::new()?.create_folder(&folder).map_err(failed)?;
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("running.lock"))
        .map_err(failed)?;
    if wait {
        lock.lock().map_err(failed)?;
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
    // SAFETY: no arguments.
    let time = unsafe { GetLocalTime() };
    LocalTime {
        year: time.wYear.into(),
        month: time.wMonth as u8,
        day: time.wDay as u8,
        hour: time.wHour as u8,
        minute: time.wMinute as u8,
        second: time.wSecond as u8,
    }
}

/// The colors of the contrast theme, if one is on.
pub fn contrast_theme() -> Option<Theme> {
    let mut theme = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: Windows fills the structure, which knows its size.
    let known = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            theme.cbSize,
            Some((&raw mut theme).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    (known.is_ok() && theme.dwFlags.contains(HCF_HIGHCONTRASTON)).then(|| {
        let colors = [
            COLOR_WINDOW,
            COLOR_WINDOWTEXT,
            COLOR_HIGHLIGHT,
            COLOR_HIGHLIGHTTEXT,
            COLOR_GRAYTEXT,
        ];
        // SAFETY: plain values. Windows has red in the lowest byte.
        let [ground, text, marked, on_marked, gray] =
            colors.map(|color| unsafe { GetSysColor(color) }.swap_bytes() >> 8);
        Theme {
            ground,
            text,
            marked,
            on_marked,
            gray,
        }
    })
}

/// Whether the user asked for fewer movements on the screen.
pub fn wants_less_motion() -> bool {
    let mut moves = BOOL(1);
    // SAFETY: Windows writes one BOOL.
    let known = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut moves).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    known.is_ok() && !moves.as_bool()
}

/// A program of Windows by its full path, so that no other one with its name can take its place.
fn system_program(name: &str) -> PathBuf {
    let mut folder = [0u16; 260];
    // SAFETY: Windows gets the length together with the buffer.
    let length = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
    let folder = String::from_utf16_lossy(&folder[..length.min(folder.len())]);
    PathBuf::from(folder).join(name)
}

fn explorer() -> Command {
    // It is one folder above the others.
    Command::new(system_program(r"..\explorer.exe"))
}

/// Opens a file in Notepad. The ending `.toml` belongs to no program on most computers.
pub fn open_text(path: &Path) -> Result<(), String> {
    Command::new(system_program("notepad.exe"))
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| files::reason(&error))
}

/// Opens a page of Windows' own settings.
pub fn open_settings_page(page: &str) {
    let _ = explorer().arg(format!("ms-settings:{page}")).spawn();
}

/// Opens a page in the user's browser.
pub fn open_page(address: &str) {
    let _ = explorer().arg(address).spawn();
}

/// Plays one of the system's own sounds.
pub fn play_sound() {
    // SAFETY: a constant name. Without such a sound, nothing plays.
    let _ = unsafe {
        PlaySoundW(
            w!("SystemAsterisk"),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM,
        )
    };
}

/// The one for the timer. Without such a sound, the usual one plays.
pub fn play_alarm() {
    // SAFETY: a constant name.
    let _ = unsafe {
        PlaySoundW(
            w!("Notification.Looping.Alarm"),
            None,
            SND_ALIAS | SND_ASYNC | SND_SYSTEM,
        )
    };
}

/// Holds the path while the user's command runs.
const PICTURE: &str = "BOOMRUST_PICTURE";

/// Puts the variable with the path where the user wrote `%1`.
///
/// `cmd` fills in variables first and looks for signs such as `&` after that. Between quotes they
/// mean nothing, and no file name can have a quote. So the path always gets quotes, also where the
/// user wrote none. This holds for `cmd` itself. A command that hands the path to another shell
/// has to protect it there.
fn with_picture(command: &str) -> String {
    let mut text = String::new();
    let mut rest = command;
    let mut in_quotes = false;
    while let Some(sign) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("%1") {
            let quote = if in_quotes { "" } else { "\"" };
            text.push_str(&format!("{quote}%{PICTURE}%{quote}"));
            rest = after;
            continue;
        }
        let mut length = sign.len_utf8();
        match sign {
            '"' => in_quotes = !in_quotes,
            // This takes the meaning from the next sign, also from a quote.
            '^' if !in_quotes && rest[1..].starts_with(['"', '^']) => length += 1,
            _ => {}
        }
        text.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    text
}

/// Runs the user's own command with the path of a picture as `%1`, and returns what it
/// printed. It can take as long as it wants, so call this on a thread of its own.
pub fn run_user_command(command: &str, picture: &Path) -> Result<String, String> {
    let command = with_picture(command);
    let mut child = Command::new(system_program("cmd.exe"))
        .raw_arg(format!("/d /s /c \"{command}\""))
        .env(PICTURE, picture)
        .creation_flags(CREATE_NO_WINDOW.0)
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
        Private::new()?.create_folder(&folder).map_err(failed)?;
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

pub fn show_in_explorer(path: &Path) {
    // Names can't have quotes on Windows.
    let _ = explorer()
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

/// Reads a number from the user's part of the registry.
pub fn user_number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    use windows::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    };
    let mut number = 0u32;
    let mut bytes = 4;
    // SAFETY: Windows writes at most the four bytes it is told about.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut number).cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS).then_some(number)
}

/// Closes a handle once this is dropped.
pub struct Owned(pub HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.0.is_null() && !self.0.is_invalid() {
            // SAFETY: this is the only owner.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

// SAFETY: handles can be used from every thread.
unsafe impl Send for Owned {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_saved_file_is_known_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("last-saved.txt");
        assert_eq!(read_path(&file), None);
        // The file may be gone by then.
        for name in [r"C:\gone\a.png", r"\\server\a b\é '.mp4"] {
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
        // Nothing in the name may run or end the argument.
        let file = TemporaryFile::new("a & echo b ^ %PATH% 'c'.txt", b"picture").unwrap();
        let path = file.path.clone();
        let output = run_user_command("type \"%1\"& echo.& echo \"%1\"", &path).unwrap();
        assert_eq!(output, format!("picture\r\n\"{}\"\r\n", path.display()));
        let reason = run_user_command("echo no>&2& exit 3", &path).unwrap_err();
        assert!(reason.contains('3') && reason.ends_with("no"), "{reason}");
        // More output than a pipe holds.
        let long = "for /l %i in (1,1,9000) do @echo 1234567890";
        assert_eq!(run_user_command(long, &path).unwrap().len(), 64 * 1024);
        drop(file);
        assert!(!path.exists() && !path.parent().unwrap().exists());
    }

    #[test]
    fn a_private_folder_is_only_for_the_user() {
        let file = TemporaryFile::new("a.txt", b"").unwrap();
        let output = Command::new(system_program("icacls.exe"))
            .arg(&file.path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        // The user, Windows itself, and nobody else.
        assert_eq!(text.matches(":(").count(), 2, "{text}");
    }

    /// No name may run anything, with or without quotes around it.
    #[test]
    fn a_strange_file_name_is_only_a_name() {
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("copy.txt");
        for name in [
            "a.png",
            "a b.png",
            "a & echo ran>ran.txt & .png",
            "a&echo.png",
            "a^b ^& c.png",
            "100% %PATH% %1.png",
            "a! !PATH!.png",
            "(a) b);,='`+.png",
            "é日.png",
        ] {
            let name = name.replace('>', "");
            let picture = folder.path().join(&name);
            fs::write(&picture, &name).unwrap();
            for command in [
                r#"copy /y "%1" "COPY""#,
                r#"copy /y %1 "COPY""#,
                r#"echo "x" ^" %1 & copy /y %1 "COPY""#,
            ] {
                let command = command.replace("COPY", copy.to_str().unwrap());
                let result = run_user_command(&command, &picture);
                assert!(result.is_ok(), "{command} {name}: {result:?}");
                assert_eq!(fs::read_to_string(&copy).unwrap(), name, "{command}");
                fs::remove_file(&copy).unwrap();
            }
            fs::remove_file(&picture).unwrap();
        }
        let picture = folder.path().join("a & echo ran.png");
        let said = run_user_command("echo %1", &picture).unwrap();
        assert_eq!(said.lines().count(), 1, "{said}");
        let own = run_user_command("echo one! two^& %BOOMRUST_PICTURE:~0,1%", &picture);
        assert!(own.unwrap().starts_with("one! two& "));
    }
}
