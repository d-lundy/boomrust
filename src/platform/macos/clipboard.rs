//! Pictures and text on the clipboard.
//!
//! Pictures go there as PNG marked as sRGB. macOS offers them to other apps as TIFF too.

use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
    NSPasteboardTypeString, NSPasteboardTypeTIFF,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};

use crate::core::{
    files::{self, Format},
    picture::{Picture, byte_size},
};

pub fn copy_picture(picture: &Picture) -> Result<(), String> {
    write_picture(&NSPasteboard::generalPasteboard(), picture)
}

pub fn picture() -> Result<Picture, String> {
    read_picture(&NSPasteboard::generalPasteboard())
}

/// The PNG that boomrust has just put on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    // SAFETY: the type is a constant of the system.
    let png = NSPasteboard::generalPasteboard().dataForType(unsafe { NSPasteboardTypePNG })?;
    Some(png.to_vec())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: the type is a constant of the system.
    let done =
        board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    done.then_some(()).ok_or_else(refused)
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
    fn an_empty_or_text_clipboard_gives_a_reason() {
        with_private_board(|board| {
            assert!(read_picture(board).is_err());
            board.setString_forType(&NSString::from_str("hi"), unsafe { NSPasteboardTypeString });
            assert!(read_picture(board).unwrap_err().contains("no picture"));
        });
    }
}
