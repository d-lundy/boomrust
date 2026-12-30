//! Questions and messages, shown by the desktop.

use std::{
    cell::Cell,
    ffi::OsStr,
    future::Future,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use zbus::Variant;

use super::{
    MainThread, app,
    bus::{self, Answer, Options},
    events, notice, system,
};
use crate::core::files::Format;

thread_local! {
    static OPEN: Cell<u32> = const { Cell::new(0) };
}

/// Other work goes on while a dialog is open, so the app has to ask before it starts anything
/// that would get in its way.
pub fn is_open() -> bool {
    OPEN.get() > 0
}

fn while_open<R>(run: impl FnOnce() -> R) -> R {
    // It would cover the dialog.
    app::end_drawing();
    OPEN.set(OPEN.get() + 1);
    let result = run();
    OPEN.set(OPEN.get() - 1);
    result
}

/// Tells what went wrong, while everything else goes on. The desktop may take long to show it.
pub fn error_soon(title: &str, reason: &str) {
    let (title, reason) = (title.to_owned(), reason.to_owned());
    std::thread::spawn(move || show_error(&title, &reason));
}

/// The same for a process that ends right after it. It does not wait for the user.
pub fn error(_: MainThread, title: &str, reason: &str) {
    show_error(title, reason);
}

fn show_error(title: &str, reason: &str) {
    if notice::tell(title, reason) {
        return;
    }
    // Small desktops may have nothing for messages.
    let text = format!("{title}\n\n{reason}");
    let shown = Command::new("zenity")
        .args(["--error", "--no-markup", "--title=boomrust", "--text"])
        .arg(&text)
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            Command::new("kdialog")
                .args(["--title", "boomrust", "--error"])
                .arg(&text)
                .stderr(Stdio::null())
                .spawn()
        });
    match shown {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(_) => eprintln!("{text}"),
    }
}

/// Asks for a line of text. `None` means that the user cancelled, or has to write it into the
/// settings file, which opens then.
pub fn ask_text(
    title: &str,
    text: &str,
    now: &str,
) -> impl Future<Output = Option<String>> + use<> {
    let (title, text, now) = (title.to_owned(), text.to_owned(), now.to_owned());
    events::later(move || {
        let asked = Command::new("zenity")
            .args(["--entry", "--width=480", "--title", &title])
            .arg(format!(
                "--text={}",
                text.replace('&', "&amp;").replace('<', "&lt;")
            ))
            .arg(format!("--entry-text={now}"))
            .stderr(Stdio::null())
            .output()
            .or_else(|_| {
                Command::new("kdialog")
                    .args(["--title", &title, "--inputbox", &text, &now])
                    .stderr(Stdio::null())
                    .output()
            });
        match asked {
            Ok(answer) => {
                let line = String::from_utf8_lossy(&answer.stdout);
                answer.status.success().then(|| line.trim().to_owned())
            }
            Err(_) => {
                let _ = system::open_text(system::settings_file().path());
                None
            }
        }
    })
}

/// Asks where to save a picture.
pub fn save_path(name: &str, format: Format, folder: Option<&Path>) -> Option<PathBuf> {
    let (name, folder) = (name.to_owned(), folder.map(Path::to_owned));
    while_open(|| events::wait_for(move || ask_where(&name, format, folder.as_deref())))
}

/// The same for the windows, which have a loop of their own.
pub fn save_path_later(
    name: &str,
    format: Format,
    folder: Option<&Path>,
) -> impl Future<Output = Option<PathBuf>> + use<> {
    let (name, folder) = (name.to_owned(), folder.map(Path::to_owned));
    events::later(move || ask_where(&name, format, folder.as_deref()))
}

fn ask_where(name: &str, format: Format, folder: Option<&Path>) -> Option<PathBuf> {
    let known = Format::ALL.map(Format::extension);
    ask_for_file("picture", name, format.extension(), &known, folder)
}

/// The same for a video.
pub fn save_video_path(_: MainThread, name: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let (name, folder) = (name.to_owned(), folder.map(Path::to_owned));
    while_open(|| {
        events::wait_for(move || ask_for_file("video", &name, "mp4", &["mp4"], folder.as_deref()))
    })
}

/// Asks whether to do the first or the second. `None` if this desktop has nothing to ask with.
pub fn choose(_: MainThread, title: &str, text: &str, first: &str, second: &str) -> Option<bool> {
    let [title, text, first, second] = [title, text, first, second].map(str::to_owned);
    let text = format!("{title}\n\n{text}");
    while_open(|| {
        events::wait_for(move || {
            let mut zenity = Command::new("zenity");
            zenity.args([
                "--question",
                "--no-markup",
                "--title=boomrust",
                "--text",
                &text,
            ]);
            zenity.args(["--ok-label", &first, "--cancel-label", &second]);
            let mut kdialog = Command::new("kdialog");
            kdialog.args(["--title", "boomrust", "--yesno", &text]);
            kdialog.args(["--yes-label", &first, "--no-label", &second]);
            let mut ways = [zenity, kdialog].into_iter();
            let answer = ways.find_map(|mut way| way.stderr(Stdio::null()).status().ok())?;
            match answer.code() {
                Some(0) => Some(true),
                Some(1) => Some(false),
                // It could not even show the question.
                _ => None,
            }
        })
    })
}

/// The desktop itself asks before replacing a file. `known` are the extensions that fit.
fn ask_for_file(
    what: &str,
    name: &str,
    extension: &str,
    known: &[&str],
    folder: Option<&Path>,
) -> Option<PathBuf> {
    let patterns = known.iter().map(|known| (0u32, format!("*.{known}")));
    let patterns: Vec<_> = patterns.collect();
    let mut options = Options::new();
    options.insert("accept_label", "Save".into());
    options.insert("current_name", format!("{name}.{extension}").into());
    options.insert("filters", vec![(format!("A {what}"), patterns)].into());
    // Without one, or if it is gone, the desktop would start in the home folder.
    let folder = folder.filter(|folder| folder.is_dir());
    let folder = folder.map_or_else(system::pictures_folder, Path::to_owned);
    let mut bytes = folder.into_os_string().into_vec();
    bytes.push(0);
    options.insert("current_folder", bytes.into());
    let answer = bus::ask_portal("FileChooser", "SaveFile", options, |options| {
        ("", format!("Save {what}"), options)
    });
    match answer {
        Ok(Answer::Yes(mut results)) => {
            let uris = results.remove("uris").map(Variant::from)?;
            let uris = Vec::<String>::try_from(uris).ok()?;
            Some(with_extension(
                bus::from_uri(uris.first()?)?,
                extension,
                known,
            ))
        }
        Ok(_) => None,
        Err(_) => {
            // Saving somewhere is better than losing the picture.
            let folder = system::pictures_folder();
            let path = free_name(folder.join(format!("{name}.{extension}")));
            notice::tell(
                "This desktop has no dialog to save files",
                &format!(
                    "The {what} goes to {}. You can choose a folder in boomrust's settings.",
                    path.display()
                ),
            );
            Some(path)
        }
    }
}

/// The dialog takes any name, but the name decides about the kind of file.
fn with_extension(path: PathBuf, extension: &str, known: &[&str]) -> PathBuf {
    let is_known = |own: &OsStr| known.iter().any(|known| own.eq_ignore_ascii_case(known));
    // Both spellings are common.
    let is_jpeg = |own: &OsStr| known.contains(&"jpg") && own.eq_ignore_ascii_case("jpeg");
    if path
        .extension()
        .is_some_and(|own| is_known(own) || is_jpeg(own))
    {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(extension);
    // Nobody was asked about this name.
    free_name(name.into())
}

fn free_name(path: PathBuf) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_owned();
    let extension = path.extension().unwrap_or_default().to_owned();
    let mut free = path.clone();
    let mut number = 1;
    while free.exists() {
        number += 1;
        let mut name = stem.clone();
        name.push(format!(" {number}."));
        name.push(&extension);
        free = path.with_file_name(name);
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gets_the_missing_extension_but_replaces_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        let pictures = Format::ALL.map(Format::extension);
        let finish = |name| with_extension(path(name), "png", &pictures);
        assert_eq!(finish("a.JPG"), path("a.JPG"));
        assert_eq!(finish("a.jpeg"), path("a.jpeg"));
        assert_eq!(finish("a.b"), path("a.b.png"));
        let video = with_extension(path("a.png"), "mp4", &["mp4"]);
        assert_eq!(video, path("a.png.mp4"));
        std::fs::write(path("a.b.png"), "").unwrap();
        assert_eq!(finish("a.b"), path("a.b 2.png"));
    }
}
