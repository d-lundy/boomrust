//! Pictures and text on the clipboard.
//!
//! On Linux the clipboard holds nothing itself: the program that copied something has to hand it
//! over whenever another one asks. A small process of its own does that, so that a copy outlives
//! the window it came from, and ends as soon as something else is copied.

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    thread,
};

use super::{system, wayland::selection as wayland, x11::selection as x11};
use crate::core::{
    clip::{self, Clip},
    files::{self, Format},
    history::{self, Content, Entry, Look},
    picture::Picture,
};

pub const PNG: &str = "image/png";
const PICTURES: [&str; 3] = [PNG, "image/jpeg", "image/webp"];
const TEXTS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];
/// Copied files, one address in each line.
const FILES: &str = "text/uri-list";
const HTML: &str = "text/html";
const RTF: [&str; 2] = ["text/rtf", "application/rtf"];
const READY: &str = "ready";

/// A kind of data, and what a program gets that asks for it.
pub type Offer<'a> = (&'a str, &'a [u8]);
/// Gets what is copied in this format.
pub type Get<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

pub fn copy_picture(picture: &Picture) -> Result<(), String> {
    hand_over("picture", &files::encode(picture, Format::Png, 0)?)
}

pub fn copy_text(text: &str) -> Result<(), String> {
    hand_over("text", text.as_bytes())
}

/// Text that histories leave out, such as a password.
pub fn copy_secret(text: &str) -> Result<(), String> {
    hand_over("secret", text.as_bytes())
}

pub fn copy_with_look(text: &str, look: Option<&Look>) -> Result<(), String> {
    let entry = Entry {
        id: 0,
        time: 0,
        is_pinned: false,
        content: Content::Text(text.into(), look.cloned()),
    };
    let mut bytes = Vec::new();
    history::write(&mut bytes, &[entry]).map_err(|error| files::reason(&error))?;
    hand_over("entry", &bytes)
}

/// Starts the process that keeps the copy, and waits until other programs can get it.
fn hand_over(kind: &str, bytes: &[u8]) -> Result<(), String> {
    let failed = |error: std::io::Error| files::reason(&error);
    let mut child = Command::new(system::PROGRAM)
        .args(["--serve-clipboard", kind])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let sent = child.stdin.take().map(|mut input| input.write_all(bytes));
    let mut line = String::new();
    if let Some(output) = child.stdout.take() {
        let _ = BufReader::new(output).read_line(&mut line);
    }
    // Someone has to notice its end, or it would stay on the list of processes.
    thread::spawn(move || child.wait());
    match line.trim_end() {
        READY if matches!(sent, Some(Ok(()))) => Ok(()),
        "" | READY => Err("The clipboard could not be used.".into()),
        reason => Err(reason.into()),
    }
}

/// The process that keeps a copy: `boomrust --serve-clipboard <kind>`.
pub fn serve(kind: &str) -> bool {
    let mut bytes = Vec::new();
    if std::io::stdin().lock().read_to_end(&mut bytes).is_err() {
        return false;
    }
    let entry = (kind == "entry").then(|| history::read(&mut bytes.as_slice()));
    let entry = entry
        .flatten()
        .and_then(|entries| entries.into_iter().next());
    let entry = entry.map(|entry| entry.content);
    let offers: Vec<Offer> = match (kind, &entry) {
        ("secret", _) => {
            let text = TEXTS.map(|kind| (kind, bytes.as_slice()));
            let mark: Offer = (clip::PASSWORD_HINT, b"secret");
            [mark].into_iter().chain(text).collect()
        }
        ("text", _) => TEXTS.map(|kind| (kind, bytes.as_slice())).into(),
        ("picture", _) => vec![(PNG, &bytes)],
        (_, Some(Content::Text(text, look))) => {
            let look: Vec<Offer> = match look {
                None => Vec::new(),
                Some(Look::Html(html)) => vec![(HTML, html)],
                Some(Look::Rtf(rtf)) => RTF.map(|kind| (kind, &**rtf)).into(),
            };
            let text = TEXTS.map(|kind| (kind, text.as_bytes()));
            look.into_iter().chain(text).collect()
        }
        _ => return false,
    };
    let ready = || {
        println!("{READY}");
        // Nobody reads more than that line.
        let _ = std::io::stdout().flush();
    };
    let served = match system::has_wayland() {
        true => wayland::serve(&offers, ready),
        false => None,
    };
    match served.unwrap_or_else(|| x11::serve(&offers, ready)) {
        Ok(()) => true,
        Err(reason) => {
            // After a while, nobody listens any more.
            let _ = writeln!(std::io::stdout(), "{reason}");
            false
        }
    }
}

/// What another program has copied, for the history.
pub fn copied() -> Clip {
    let found = match system::has_wayland() {
        true => wayland::copied(choose),
        false => None,
    };
    found.unwrap_or_else(|| x11::copied(choose).unwrap_or(Clip::Nothing))
}

fn is_file_list(list: &[u8]) -> bool {
    let mut lines = list.split(|letter| matches!(letter, b'\r' | b'\n'));
    lines.any(|line| line.starts_with(b"file:"))
}

fn choose(kinds: &[String], get: &mut Get) -> Clip {
    if kinds.iter().any(|kind| clip::is_secret(kind)) {
        return Clip::Nothing;
    }
    // Files are not kept, also if their paths are there as text. A link can have the same kind.
    if kinds.iter().any(|kind| kind == FILES) && get(FILES).is_some_and(|list| is_file_list(&list))
    {
        return Clip::Nothing;
    }
    let mut first = |wanted: &[&str]| {
        let kind = wanted
            .iter()
            .find(|kind| kinds.iter().any(|k| k == *kind))?;
        get(kind)
    };
    let text = first(&TEXTS).map(|text| String::from_utf8_lossy(&text).into_owned());
    let text = Clip::text(text, || {
        let html = first(&[HTML]);
        clip::look(html, || first(&RTF))
    });
    let picture = || files::decode(&first(&PICTURES)?).ok().map(Clip::Picture);
    text.or_else(picture).unwrap_or(Clip::Nothing)
}

pub fn picture() -> Result<Picture, String> {
    let nothing = "There is no picture on the clipboard.";
    let bytes = read(&PICTURES)?.ok_or(nothing)?;
    files::decode(&bytes)
}

/// The PNG that boomrust has just put on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    read(&[PNG]).ok().flatten()
}

pub fn text() -> Option<String> {
    String::from_utf8(read(&TEXTS).ok().flatten()?).ok()
}

fn read(kinds: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let found = match system::has_wayland() {
        true => wayland::read(kinds),
        false => None,
    };
    found.unwrap_or_else(|| x11::read(kinds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(offers: &[Offer]) -> Clip {
        let kinds: Vec<String> = offers.iter().map(|(kind, _)| (*kind).into()).collect();
        choose(&kinds, &mut |wanted| {
            let found = offers.iter().find(|(kind, _)| *kind == wanted);
            found.map(|(_, bytes)| bytes.to_vec())
        })
    }

    #[test]
    fn text_comes_before_a_picture_and_secrets_never() {
        let picture = Picture::new(1, 1, vec![1, 2, 3, 255]).unwrap();
        let png = files::encode(&picture, Format::Png, 0).unwrap();
        assert_eq!(clip(&[]), Clip::Nothing);
        assert_eq!(clip(&[(PNG, &png)]), Clip::Picture(picture));
        let look = Look::Html(b"<b>a</b>".as_slice().into());
        let text = [(PNG, &*png), ("UTF8_STRING", b"a"), (HTML, b"<b>a</b>")];
        assert_eq!(clip(&text), Clip::Text("a".into(), Some(look)));
        let secret = [
            ("UTF8_STRING", &b"a"[..]),
            ("x-kde-passwordManagerHint", b"secret"),
        ];
        assert_eq!(clip(&secret), Clip::Nothing);
        assert_eq!(clip(&[(PNG, b"broken")]), Clip::Nothing);
        let file = [
            (FILES, &b"# x\r\nfile:///a\r\n"[..]),
            ("UTF8_STRING", b"/a"),
        ];
        assert_eq!(clip(&file), Clip::Nothing);
        let link = [(FILES, &b"https://a"[..]), ("UTF8_STRING", b"https://a")];
        assert_eq!(clip(&link), Clip::Text("https://a".into(), None));
    }
}
