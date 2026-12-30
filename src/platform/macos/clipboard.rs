//! Pictures and text on the clipboard.
//!
//! Pictures go there as PNG marked as sRGB. macOS offers them to other apps as TIFF too.

use objc2::rc::Retained;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypeFileURL,
    NSPasteboardTypeHTML, NSPasteboardTypePNG, NSPasteboardTypeRTF, NSPasteboardTypeString,
    NSPasteboardTypeTIFF,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};

use crate::core::{
    clip::{self, Clip},
    files::{self, Format},
    history::Look,
    picture::{Picture, byte_size},
};

/// The clipboard. `BOOMRUST_CLIPBOARD` names another one in tests, which leaves the user's alone.
pub(super) fn board() -> Retained<NSPasteboard> {
    match super::timing::for_tests("BOOMRUST_CLIPBOARD").and_then(|name| name.into_string().ok()) {
        Some(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(&name)),
        None => NSPasteboard::generalPasteboard(),
    }
}

pub fn copy_picture(picture: &Picture) -> Result<(), String> {
    write_picture(&board(), picture)
}

pub fn picture() -> Result<Picture, String> {
    read_picture(&board())
}

/// The PNG that boomrust has just put on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    // SAFETY: the type is a constant of the system.
    let png = board().dataForType(unsafe { NSPasteboardTypePNG })?;
    Some(png.to_vec())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    copy_with_look(text, None)
}

pub fn copy_with_look(text: &str, look: Option<&Look>) -> Result<(), String> {
    write_text(&board(), text, look)
}

/// Text that histories leave out, such as a password.
pub fn copy_secret(text: &str) -> Result<(), String> {
    write_secret(&board(), text)
}

/// What another app has copied, for the history.
pub fn copied() -> Clip {
    read_clip(&board())
}

fn write_text(board: &NSPasteboard, text: &str, look: Option<&Look>) -> Result<(), String> {
    board.clearContents();
    // SAFETY: the types are constants of the system.
    let done = unsafe {
        if let Some(look) = look {
            let (kind, bytes) = match look {
                Look::Html(bytes) => (NSPasteboardTypeHTML, bytes),
                Look::Rtf(bytes) => (NSPasteboardTypeRTF, bytes),
            };
            // Without it, the text is still worth having.
            board.setData_forType(Some(&NSData::with_bytes(bytes)), kind);
        }
        board.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
    };
    done.then_some(()).ok_or_else(refused)
}

/// The mark comes first, so that nobody sees the text without it.
fn write_secret(board: &NSPasteboard, text: &str) -> Result<(), String> {
    let text = NSString::from_str(text);
    let mark = NSString::from_str(clip::CONCEALED);
    board.clearContents();
    let is_marked = board.setString_forType(&NSString::new(), &mark);
    // SAFETY: the type is a constant of the system.
    let done = is_marked && board.setString_forType(&text, unsafe { NSPasteboardTypeString });
    done.then_some(()).ok_or_else(refused)
}

fn read_clip(board: &NSPasteboard) -> Clip {
    let before = board.changeCount();
    let kinds = board.types().unwrap_or_default();
    // SAFETY: the type is a constant of the system.
    let file = unsafe { NSPasteboardTypeFileURL };
    // The text next to a file is only its name.
    if kinds
        .iter()
        .any(|kind| clip::is_secret(&kind.to_string()) || &*kind == file)
    {
        return Clip::Nothing;
    }
    // SAFETY: the types are constants of the system.
    let text = unsafe { board.stringForType(NSPasteboardTypeString) };
    let found = Clip::text(text.map(|text| text.to_string()), || {
        // SAFETY: as above.
        let (html, rtf) = unsafe { (NSPasteboardTypeHTML, NSPasteboardTypeRTF) };
        let bytes = |kind| board.dataForType(kind).map(|data| data.to_vec());
        clip::look(bytes(html), || bytes(rtf))
    });
    let found = found
        .or_else(|| read_picture(board).ok().map(Clip::Picture))
        .unwrap_or(Clip::Nothing);
    // Something else came in between, and that can be a secret.
    if board.changeCount() == before {
        found
    } else {
        Clip::Nothing
    }
}

fn refused() -> String {
    "macOS did not accept the copy.".into()
}

fn write_picture(board: &NSPasteboard, picture: &Picture) -> Result<(), String> {
    let png = files::encode(picture, Format::Png, 0)?;
    board.clearContents();
    // SAFETY: the type is a constant of the system.
    let done = board.setData_forType(Some(&NSData::from_vec(png)), unsafe { NSPasteboardTypePNG });
    done.then_some(()).ok_or_else(refused)
}

fn read_picture(board: &NSPasteboard) -> Result<Picture, String> {
    let nothing = || "There is no picture on the clipboard.".to_string();
    // SAFETY: the types are constants of the system.
    let types = unsafe { [NSPasteboardTypePNG, NSPasteboardTypeTIFF] };
    board
        .availableTypeFromArray(&NSArray::from_slice(&types))
        .ok_or_else(nothing)?;
    // SAFETY: as above.
    if let Some(png) = board.dataForType(unsafe { NSPasteboardTypePNG }) {
        return files::decode(&png.to_vec());
    }
    let tiff = board
        .dataForType(unsafe { NSPasteboardTypeTIFF })
        .ok_or_else(nothing)?;
    // boomrust does not read TIFF itself, so macOS turns it into PNG.
    let picture = NSBitmapImageRep::imageRepWithData(&tiff).ok_or_else(nothing)?;
    let side = |side: isize| u32::try_from(side).unwrap_or(0);
    byte_size(side(picture.pixelsWide()), side(picture.pixelsHigh()))?;
    // SAFETY: there are no properties.
    let png = unsafe {
        picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or_else(nothing)?;
    files::decode(&png.to_vec())
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, PoisonError};

    use super::*;

    fn sample() -> Picture {
        let rgba = (0..64u8)
            .flat_map(|n| [n * 4, 255 - n * 4, n * 3, 255])
            .collect();
        Picture::new(8, 8, rgba).unwrap()
    }

    /// Uses a private clipboard, so the user's own is left alone.
    fn with_private_board(test: impl FnOnce(&NSPasteboard)) {
        // macOS mixes up clipboards that several threads use at once. boomrust itself uses
        // them only on the main thread.
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let board = NSPasteboard::pasteboardWithUniqueName();
        test(&board);
        // SAFETY: NSPasteboard has this method, and the board is not used afterwards.
        let _: () = unsafe { objc2::msg_send![&board, releaseGlobally] };
    }

    #[test]
    fn a_copied_picture_comes_back_exactly() {
        with_private_board(|board| {
            write_picture(board, &sample()).unwrap();
            assert_eq!(read_picture(board).unwrap(), sample());
        });
    }

    #[test]
    fn a_tiff_from_another_app_can_be_read() {
        with_private_board(|board| {
            write_picture(board, &sample()).unwrap();
            // SAFETY: the types are constants of the system.
            let tiff = board
                .dataForType(unsafe { NSPasteboardTypeTIFF })
                .expect("macOS offers a PNG as TIFF");
            assert!(NSBitmapImageRep::imageRepWithData(&tiff).is_some());
            board.clearContents();
            board.setData_forType(Some(&tiff), unsafe { NSPasteboardTypeTIFF });
            assert_eq!(read_picture(board).unwrap(), sample());
        });
    }

    #[test]
    fn a_text_comes_back_with_its_look() {
        with_private_board(|board| {
            assert_eq!(read_clip(board), Clip::Nothing);
            let look = Look::Html(b"<b>hi</b>".as_slice().into());
            write_text(board, "hi", Some(&look)).unwrap();
            assert_eq!(read_clip(board), Clip::Text("hi".into(), Some(look)));
            write_text(board, "hi", None).unwrap();
            assert_eq!(read_clip(board), Clip::Text("hi".into(), None));
            write_picture(board, &sample()).unwrap();
            assert_eq!(read_clip(board), Clip::Picture(sample()));
        });
    }

    #[test]
    fn secrets_and_files_are_left_alone() {
        with_private_board(|board| {
            for kind in [
                "org.nspasteboard.ConcealedType",
                "org.nspasteboard.TransientType",
                "public.file-url",
            ] {
                write_text(board, "secret", None).unwrap();
                board.setString_forType(&NSString::from_str(""), &NSString::from_str(kind));
                assert_eq!(read_clip(board), Clip::Nothing, "{kind}");
            }
        });
    }

    #[test]
    fn a_secret_can_be_pasted_and_is_not_kept() {
        with_private_board(|board| {
            write_secret(board, "pass word").unwrap();
            assert_eq!(read_clip(board), Clip::Nothing);
            // SAFETY: the type is a constant of the system.
            let text = board.stringForType(unsafe { NSPasteboardTypeString });
            assert_eq!(text.unwrap().to_string(), "pass word");
        });
    }

    #[test]
    fn an_empty_or_text_clipboard_gives_a_reason() {
        with_private_board(|board| {
            assert!(read_picture(board).is_err());
            board.setString_forType(&NSString::from_str("hi"), unsafe { NSPasteboardTypeString });
            assert!(read_picture(board).unwrap_err().contains("no picture"));
        });
    }
}
