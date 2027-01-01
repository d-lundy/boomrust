//! What the windows need from the rest of the computer. Tests use a stand-in, so they never
//! touch the clipboard, the disk or the real settings.

#[cfg(not(target_os = "linux"))]
use std::future::ready;
use std::{
    io::{Write, stdout},
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    core::{
        clip::Clip,
        files::{self, Format, LocalTime},
        history::{Look, Source},
        library::Saved,
        message::{self, FromWindow},
        monitor::Counters,
        picture::Picture,
        ports::Open,
        search::Program,
        settings::{SettingsFile, Switch},
        shortcut::{Keeper, Shortcut},
        trim::Time,
        vault::{self, Key, Part},
    },
    platform::{self, permission::Permission},
};

pub type Shared = Rc<dyn Outside>;

/// What the user says to a question, later or already now.
pub type Answer<T> = Pin<Box<dyn Future<Output = Option<T>>>>;

/// Gives the picture that a video shows at a time.
pub type ReadVideo = Box<dyn FnMut(Time) -> Result<Picture, String>>;
/// The pictures are not longer than this number of pixels on any side.
pub type OpenVideo = fn(&Path, u32) -> Result<ReadVideo, String>;

/// Can take seconds if the program that copied the text hangs. So call it in the background, also because
/// that program can be this one, which then has to answer meanwhile.
pub type ReadText = Box<dyn FnOnce() -> Option<String> + Send>;

pub trait Outside {
    fn settings_file(&self) -> SettingsFile;
    /// Tells the menu bar process something.
    fn send(&self, message: FromWindow);
    fn copy_picture(&self, picture: &Picture) -> Result<(), String>;
    /// Keeps the picture on top of all windows, even after this one is closed.
    fn pin(&self, picture: &Picture) -> Result<(), String>;
    fn paste_picture(&self) -> Result<Picture, String>;
    fn copy_text(&self, text: &str) -> Result<(), String>;
    /// The same for a password. Clipboard histories leave it out.
    fn copy_secret(&self, text: &str) -> Result<(), String>;
    /// Reads the text on the clipboard. Not if it is a secret, or too long.
    fn copied_text(&self) -> ReadText;
    fn open_ports(&self) -> Result<Vec<Open>, String>;

    /// Reads the system's counters. It can take a moment, so call it in the background.
    fn counters(&self) -> fn() -> Result<Counters, String>;
    /// The function that looks for programs. It runs on a thread of its own.
    fn programs(&self) -> fn() -> Vec<Program>;
    fn start_program(&self, program: &Program) -> Result<(), String>;
    /// Ends the program, if it still has this port. Unless it has to be `at_once`, it can still save something,
    /// where the system has a way for that.
    fn end_program(&self, open: &Open, at_once: bool) -> Result<(), String>;
    /// Ends all that runs under this name.
    fn end_all(&self, name: &str, at_once: bool) -> Result<(), String>;
    fn copy_with_look(&self, text: &str, look: Option<&Look>) -> Result<(), String>;
    /// A whole picture that was copied or captured.
    fn kept_picture(&self, source: Source, key: &Key, id: u64) -> Option<Picture>;
    /// The function that loads a small one. It runs in the background.
    fn preview(&self) -> fn(Source, &Key, u64) -> Option<Picture>;
    /// The function that opens a video. It runs on a thread of its own, together with what it returns.
    fn video(&self) -> OpenVideo;
    /// Why this tool is not possible here.
    /// The function that lists the files that were saved and are still there, newest first. Also for the
    /// background.
    fn saved_files(&self) -> fn() -> Vec<Saved>;
    /// Shows it in the file manager.
    fn show_file(&self, path: &Path);
    /// The user can get it back from there.
    fn trash(&self) -> fn(&Path) -> Result<(), String>;
    fn tool_problem(&self, tool: Switch) -> Option<&'static str>;
    /// Why it can't be kept after boomrust quits.
    fn save_history_problem(&self) -> Option<&'static str>;
    /// What the user has to allow for it.
    fn history_advice(&self) -> Option<&'static str>;
    /// Seconds since 1970.
    fn now(&self) -> u64;
    /// The function that reads text in a picture. It runs in the background.
    fn recognize(&self) -> fn(&Picture) -> Result<String, String>;
    /// What the user has to do before text can be read.
    fn text_problem(&self) -> Option<&'static str>;
    /// Asks the user where to save. The path always has a known extension.
    fn ask_where_to_save(
        &self,
        name: &str,
        format: Format,
        folder: Option<&Path>,
    ) -> Answer<PathBuf>;
    /// Asks for a shell command. `None` means that the user cancelled.
    fn ask_for_command(&self, now: &str) -> Answer<String>;
    fn local_time(&self) -> LocalTime;
    /// The key of the event that is being handled, by its place on the keyboard.
    fn pressed_key(&self) -> Option<&'static str>;
    /// Whether the system keeps this shortcut for itself.
    fn is_used_by_system(&self, shortcut: Shortcut) -> bool;
    fn open_keyboard_settings(&self);
    /// Who decides which keys capture.
    fn keeper(&self) -> Keeper;
    /// What a shortcut of the desktop has to run, if the user has to make it. `action` is a word of
    /// the command line, such as `capture`.
    fn own_command(&self, action: &str) -> String;
    /// Where the user adds a shortcut in this desktop, and what has to go there.
    fn shortcut_steps(&self, action: &str) -> (&'static str, String);
    /// Whether the desktop only gives one picture of all displays.
    fn has_one_picture(&self) -> bool;
    /// Whether the desktop asks which display a recording may show.
    fn asks_for_display(&self) -> bool;
    /// Whether the desktop has a place for the icon.
    fn has_tray(&self) -> bool;
    fn log_file(&self) -> PathBuf;
    /// Opens the settings file in the user's text editor.
    fn open_settings_file(&self) -> Result<(), String>;
    /// The function that checks the permission. It can take a moment, so it runs in the
    /// background.
    fn permission(&self) -> fn() -> Permission;
    fn request_permission(&self);
    /// Whether boomrust may move the windows of others.
    fn permission_to_move(&self) -> fn() -> Permission;
    fn request_permission_to_move(&self);
    /// Whether this boomrust can look for a newer version.
    fn has_updates(&self) -> bool;
    fn starts_at_login(&self) -> bool;
    fn set_start_at_login(&self, on: bool) -> Result<(), String>;
}

pub struct Computer;

pub(super) fn kept(source: Source, key: &Key, id: u64, part: Part) -> Option<Picture> {
    let png = vault::load(key, &platform::history::folder_of(source), id, part)?;
    files::decode(&png).ok()
}

impl Outside for Computer {
    fn settings_file(&self) -> SettingsFile {
        platform::system::settings_file()
    }

    fn send(&self, message: FromWindow) {
        // If the menu bar process is gone, there is nobody left to tell.
        let mut out = stdout().lock();
        let _ = writeln!(out, "{}", message.to_line()).and_then(|()| out.flush());
    }

    fn pin(&self, picture: &Picture) -> Result<(), String> {
        // The menu bar process shows it, because this one ends with its window.
        let mut out = stdout().lock();
        writeln!(out, "{}", FromWindow::Pin.to_line())
            .and_then(|()| message::write_picture(&mut out, picture))
            .map_err(|error| files::reason(&error))
    }

    fn copy_picture(&self, picture: &Picture) -> Result<(), String> {
        platform::clipboard::copy_picture(picture)
    }

    fn paste_picture(&self) -> Result<Picture, String> {
        platform::clipboard::picture()
    }

    fn copy_text(&self, text: &str) -> Result<(), String> {
        platform::clipboard::copy_text(text)
    }

    fn copy_secret(&self, text: &str) -> Result<(), String> {
        platform::clipboard::copy_secret(text)
    }

    fn copied_text(&self) -> ReadText {
        let read = || match platform::clipboard::copied() {
            Clip::Text(text, _) => Some(text),
            _ => None,
        };
        // macOS does not promise that other threads may read it, and has the text already.
        if cfg!(target_os = "macos") {
            let text = read();
            return Box::new(|| text);
        }
        Box::new(read)
    }

    fn open_ports(&self) -> Result<Vec<Open>, String> {
        platform::ports::list()
    }

    fn counters(&self) -> fn() -> Result<Counters, String> {
        platform::monitor::look
    }

    fn programs(&self) -> fn() -> Vec<Program> {
        platform::programs::list
    }

    fn start_program(&self, program: &Program) -> Result<(), String> {
        platform::programs::start(program)
    }

    fn end_program(&self, open: &Open, at_once: bool) -> Result<(), String> {
        platform::ports::end(open, at_once)
    }

    fn end_all(&self, name: &str, at_once: bool) -> Result<(), String> {
        platform::ending::end_all(name, at_once)
    }

    fn copy_with_look(&self, text: &str, look: Option<&Look>) -> Result<(), String> {
        platform::clipboard::copy_with_look(text, look)
    }

    fn kept_picture(&self, source: Source, key: &Key, id: u64) -> Option<Picture> {
        kept(source, key, id, Part::Picture)
    }

    fn preview(&self) -> fn(Source, &Key, u64) -> Option<Picture> {
        |source, key, id| kept(source, key, id, Part::Preview)
    }

    fn video(&self) -> OpenVideo {
        |path, longest| {
            let mut video = platform::video_pictures::Video::open(path, longest)?;
            Ok(Box::new(move |at| video.picture(at)))
        }
    }

    fn saved_files(&self) -> fn() -> Vec<Saved> {
        platform::library::files
    }

    fn show_file(&self, path: &Path) {
        #[cfg(target_os = "macos")]
        platform::system::show_in_finder(path);
        #[cfg(target_os = "linux")]
        platform::system::show_in_files(path);
        #[cfg(windows)]
        platform::system::show_in_explorer(path);
    }

    fn trash(&self) -> fn(&Path) -> Result<(), String> {
        platform::trash::move_there
    }

    fn tool_problem(&self, tool: Switch) -> Option<&'static str> {
        match tool {
            Switch::ClipboardHistory => platform::clipboard_watch::problem(),
            Switch::DrawOnScreen => platform::drawing::problem(),
            Switch::SnapWindows => platform::front_window::problem(),
            _ => None,
        }
    }

    fn save_history_problem(&self) -> Option<&'static str> {
        platform::key_store::problem()
    }

    fn history_advice(&self) -> Option<&'static str> {
        platform::clipboard_watch::advice()
    }

    fn now(&self) -> u64 {
        let time = SystemTime::now().duration_since(UNIX_EPOCH);
        time.unwrap_or_default().as_secs()
    }

    fn recognize(&self) -> fn(&Picture) -> Result<String, String> {
        platform::recognize
    }

    fn text_problem(&self) -> Option<&'static str> {
        platform::text_problem()
    }

    fn ask_where_to_save(
        &self,
        name: &str,
        format: Format,
        folder: Option<&Path>,
    ) -> Answer<PathBuf> {
        #[cfg(target_os = "linux")]
        return Box::pin(platform::dialog::save_path_later(name, format, folder));
        #[cfg(not(target_os = "linux"))]
        Box::pin(ready(platform::dialog::save_path(
            platform::main_thread(),
            name,
            format,
            folder,
        )))
    }

    fn ask_for_command(&self, now: &str) -> Answer<String> {
        const TITLE: &str = "Run a command after each copy or save";
        const TEXT: &str = "\"$1\" is the path of the picture. If the command prints a link, boomrust copies it. \
             After a copy, the file is temporary and is deleted when the command ends.\n\n\
             For example: cp \"$1\" ~/Desktop";
        #[cfg(target_os = "linux")]
        return Box::pin(platform::dialog::ask_text(TITLE, TEXT, now));
        #[cfg(not(target_os = "linux"))]
        Box::pin(ready(platform::dialog::ask_text(
            platform::main_thread(),
            TITLE,
            TEXT,
            now,
        )))
    }

    fn local_time(&self) -> LocalTime {
        platform::system::local_time()
    }

    fn pressed_key(&self) -> Option<&'static str> {
        platform::keyboard::pressed_key(platform::main_thread())
    }

    fn is_used_by_system(&self, shortcut: Shortcut) -> bool {
        platform::keyboard::is_used_by_system(shortcut)
    }

    fn open_keyboard_settings(&self) {
        platform::keyboard::open_settings();
    }

    #[cfg(target_os = "linux")]
    fn keeper(&self) -> Keeper {
        platform::desktop_keys::keeper()
    }

    #[cfg(not(target_os = "linux"))]
    fn keeper(&self) -> Keeper {
        Keeper::Boomrust
    }

    #[cfg(target_os = "linux")]
    fn own_command(&self, action: &str) -> String {
        platform::system::own_command(action)
    }

    #[cfg(not(target_os = "linux"))]
    fn own_command(&self, action: &str) -> String {
        format!("boomrust {action}")
    }

    #[cfg(target_os = "linux")]
    fn shortcut_steps(&self, action: &str) -> (&'static str, String) {
        platform::system::shortcut_steps(action)
    }

    #[cfg(not(target_os = "linux"))]
    fn shortcut_steps(&self, action: &str) -> (&'static str, String) {
        ("", self.own_command(action))
    }

    #[cfg(target_os = "linux")]
    fn has_one_picture(&self) -> bool {
        platform::system::has_wayland() && platform::system::desktop_is("GNOME")
    }

    #[cfg(target_os = "linux")]
    fn asks_for_display(&self) -> bool {
        platform::system::has_wayland()
    }

    #[cfg(not(target_os = "linux"))]
    fn asks_for_display(&self) -> bool {
        false
    }

    #[cfg(not(target_os = "linux"))]
    fn has_one_picture(&self) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    fn has_tray(&self) -> bool {
        platform::has_panel()
    }

    #[cfg(not(target_os = "linux"))]
    fn has_tray(&self) -> bool {
        true
    }

    fn log_file(&self) -> PathBuf {
        platform::system::log_file()
    }

    fn open_settings_file(&self) -> Result<(), String> {
        platform::system::open_text(self.settings_file().path())
    }

    fn permission(&self) -> fn() -> Permission {
        platform::permission::check
    }

    fn request_permission(&self) {
        platform::permission::request();
    }

    fn permission_to_move(&self) -> fn() -> Permission {
        platform::front_window::permission
    }

    fn request_permission_to_move(&self) {
        platform::front_window::ask();
    }

    fn has_updates(&self) -> bool {
        platform::updates_exist()
    }

    fn starts_at_login(&self) -> bool {
        platform::login::is_on()
    }

    fn set_start_at_login(&self, on: bool) -> Result<(), String> {
        platform::login::set(on)
    }
}
