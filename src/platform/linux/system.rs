//! Small questions to the system: folders, the time, the file manager.

use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use super::bus;
pub use super::own_files::*;
use crate::core::files;

/// This program, also after an update has replaced its file.
pub const PROGRAM: &str = "/proc/self/exe";

/// The shell for the user's own command. As a login shell, it finds programs as in a terminal.
pub const SHELL: [&str; 3] = ["/bin/sh", "-l", "-c"];

/// A folder of the XDG rules, which count only full paths.
fn folder(variable: &str, usual: &str) -> PathBuf {
    let chosen = std::env::var_os(variable).map(PathBuf::from);
    let chosen = chosen.filter(|folder| folder.is_absolute());
    chosen.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(usual))
}

pub fn config_folder() -> PathBuf {
    folder("XDG_CONFIG_HOME", ".config")
}

/// Where boomrust keeps its own files. `BOOMRUST_DATA` replaces it in tests.
pub fn data_folder() -> PathBuf {
    match std::env::var_os("BOOMRUST_DATA") {
        Some(folder) => folder.into(),
        None => folder("XDG_STATE_HOME", ".local/state").join("boomrust"),
    }
}

/// Where the settings are, which people like to keep and to copy.
pub fn settings_folder() -> PathBuf {
    match std::env::var_os("BOOMRUST_DATA") {
        Some(folder) => folder.into(),
        None => config_folder().join("boomrust"),
    }
}

/// Where pictures go if the desktop has no dialog to ask.
pub fn pictures_folder() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let known = std::fs::read_to_string(config_folder().join("user-dirs.dirs"));
    let folder = pictures_in(&known.unwrap_or_default(), &home);
    folder.filter(|folder| folder.is_dir()).unwrap_or(home)
}

fn pictures_in(text: &str, home: &Path) -> Option<PathBuf> {
    let mut lines = text.lines();
    let folder = lines.find_map(|line| line.trim().strip_prefix("XDG_PICTURES_DIR="));
    let Some(folder) = folder else {
        return Some(home.join("Pictures"));
    };
    let folder = folder.trim_matches('"');
    match folder.strip_prefix("$HOME/") {
        Some(rest) => Some(home.join(rest)),
        None => Some(PathBuf::from(folder)).filter(|folder| folder.is_absolute()),
    }
}

/// Whether the user asked for fewer movements on the screen.
pub fn wants_less_motion() -> bool {
    let read = |space: &str, key: &str| {
        let answer = bus::portal("Settings", "ReadOne", &(space, key)).ok()?;
        answer.body().deserialize::<zbus::OwnedVariant>().ok()
    };
    let is_on = read("org.gnome.desktop.interface", "enable-animations");
    let is_on = is_on.and_then(|is_on| bool::try_from(is_on).ok());
    let wish = read("org.freedesktop.appearance", "reduced-motion");
    let wish = wish.and_then(|wish| u32::try_from(wish).ok());
    is_on == Some(false) || wish == Some(1)
}

/// Starts a program that is not a part of boomrust and does not wait until it ends.
fn start(program: &str, arguments: &[&std::ffi::OsStr]) -> io::Result<()> {
    const SOON: Duration = Duration::from_millis(500);
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    // What fails, fails soon.
    while start.elapsed() < SOON {
        if let Some(status) = child.try_wait()? {
            let failed = || io::Error::other(format!("It ended with {status}."));
            return status.success().then_some(()).ok_or_else(failed);
        }
        thread::sleep(Duration::from_millis(20));
    }
    thread::spawn(move || child.wait());
    Ok(())
}

/// Opens a file in the user's text editor.
pub fn open_text(path: &Path) -> Result<(), String> {
    start("xdg-open", &[path.as_os_str()]).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "The program xdg-open is missing.".into(),
        _ => files::reason(&error),
    })
}

/// Opens a page in the user's browser.
pub fn open_page(address: &str) {
    let _ = start("xdg-open", &[address.as_ref()]);
}

/// Plays one of the desktop's own sounds, if it has them.
pub fn play_sound() {
    play("screen-capture");
}

/// The one for the timer.
pub fn play_alarm() {
    play("alarm-clock-elapsed");
}

/// The names are the same on all desktops.
fn play(name: &'static str) {
    thread::spawn(move || {
        let file = format!("/usr/share/sounds/freedesktop/stereo/{name}.oga");
        for command in [
            ["canberra-gtk-play", "-i", name].as_slice(),
            &["pw-play", &file],
            &["paplay", &file],
        ] {
            let done = Command::new(command[0])
                .args(&command[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if done.is_ok_and(|status| status.success()) {
                break;
            }
        }
    });
}

pub fn show_in_files(path: &Path) {
    let shown = bus::call(
        "org.freedesktop.FileManager1",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
        "ShowItems",
        &(vec![bus::to_uri(path)], ""),
    );
    // Not every file manager can do that. Then at least its folder opens.
    if shown.is_err()
        && let Some(folder) = path.parent()
    {
        let _ = start("xdg-open", &[folder.as_os_str()]);
    }
}

/// Starts boomrust to do what this line asks.
pub fn start_for(request: &str) -> Result<(), String> {
    start_program(request)
}

/// What a shortcut of the desktop has to run.
/// `action` is a word of the command line, such as `capture`.
pub fn own_command(action: &str) -> String {
    let program = std::env::current_exe().unwrap_or_default();
    if program == std::path::Path::new("/usr/bin/boomrust") {
        return format!("boomrust {action}");
    }
    // In quotes, because folders can have spaces.
    format!("\"{}\" {action}", program.display())
}

/// Where to add a shortcut in this desktop, and what has to go there.
pub fn shortcut_steps(action: &str) -> (&'static str, String) {
    let command = own_command(action);
    if desktop_is("sway") {
        return (
            "In Sway, only you can add a shortcut. Put this line into ~/.config/sway/config, and \
             reload Sway:",
            format!("bindsym Ctrl+Shift+x exec {command}"),
        );
    }
    let place = if desktop_is("GNOME") {
        "This GNOME lets only you add a shortcut. In its Settings, open Keyboard, then View and \
         Customize Shortcuts, then Custom Shortcuts. Click Add Shortcut, and use this command:"
    } else if desktop_is("KDE") {
        "This KDE lets only you add a shortcut. In System Settings, open Shortcuts, add a command, \
         and give it your keys. The command is:"
    } else {
        "This desktop lets only you add a shortcut. In its keyboard settings, add one that runs \
         this command:"
    };
    (place, command)
}

/// Whether this desktop is, or is made from, the one with this name.
pub fn desktop_is(name: &str) -> bool {
    let names = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    names.split(':').any(|known| known == name)
}

/// Whether programs show their windows with Wayland here.
pub fn has_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_for_pictures_is_found() {
        let home = Path::new("/home/a");
        let of = |text| pictures_in(text, home);
        assert_eq!(of(""), Some("/home/a/Pictures".into()));
        let german = "# comment\nXDG_MUSIC_DIR=\"$HOME/Musik\"\nXDG_PICTURES_DIR=\"$HOME/Bilder\"";
        assert_eq!(of(german), Some("/home/a/Bilder".into()));
        assert_eq!(of("XDG_PICTURES_DIR=\"/data/p\""), Some("/data/p".into()));
        assert_eq!(of("XDG_PICTURES_DIR=\"p\""), None);
    }
}
