//! Pictures from a video, for the window that trims one. Only that window loads AVFoundation: linked in
//! the usual way, it would cost the menu bar process 2 MB from the start.

use std::path::Path;

use objc2::{
    msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_core_foundation::{CFRetained, CGSize};
use objc2_core_graphics::CGImage;
use objc2_core_media::CMTime;
use objc2_foundation::{NSError, NSString, NSURL};

use super::capture;
use crate::core::{picture::Picture, trim::Time};

const FAILED: &str = "macOS can't show this video.";

pub struct Video {
    maker: Retained<AnyObject>,
}

impl Video {
    /// The pictures are at most `longest` pixels wide and high.
    pub fn open(path: &Path, longest: u32) -> Result<Self, String> {
        let library = c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation";
        // SAFETY: a library of macOS, which stays loaded.
        unsafe { libc::dlopen(library.as_ptr(), libc::RTLD_LAZY) };
        let asset = AnyClass::get(c"AVURLAsset").ok_or(FAILED)?;
        let maker = AnyClass::get(c"AVAssetImageGenerator").ok_or(FAILED)?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str().ok_or(FAILED)?));
        let none: Option<&AnyObject> = None;
        let size = CGSize {
            width: longest.into(),
            height: longest.into(),
        };
        // SAFETY: the types are the ones that Apple documents, and no object is null.
        unsafe {
            let asset: Retained<AnyObject> =
                msg_send![asset, URLAssetWithURL: &*url, options: none];
            let maker: Allocated<AnyObject> = msg_send![maker, alloc];
            let maker: Retained<AnyObject> = msg_send![maker, initWithAsset: &*asset];
            let _: () = msg_send![&maker, setAppliesPreferredTrackTransform: Bool::YES];
            let _: () = msg_send![&maker, setMaximumSize: size];
            // Exactly this picture, and not one nearby that is easier to find.
            let exact = CMTime::new(0, 1);
            let _: () = msg_send![&maker, setRequestedTimeToleranceBefore: exact];
            let _: () = msg_send![&maker, setRequestedTimeToleranceAfter: exact];
            Ok(Self { maker })
        }
    }

    /// What the video shows at this time.
    pub fn picture(&mut self, at: Time) -> Result<Picture, String> {
        let mut error: *mut NSError = std::ptr::null_mut();
        // SAFETY: as above. The picture belongs to whoever asked for it.
        let image: Option<CFRetained<CGImage>> = unsafe {
            let image: *mut CGImage = msg_send![
                &self.maker,
                copyCGImageAtTime: CMTime::new(at, 1_000_000_000),
                actualTime: std::ptr::null_mut::<CMTime>(),
                error: &mut error
            ];
            std::ptr::NonNull::new(image).map(|image| CFRetained::from_raw(image))
        };
        match image {
            Some(image) => capture::read(&image),
            // SAFETY: macOS sets the error if there is no picture, and it lives until this ends.
            None => Err(unsafe { error.as_ref() }.map_or(FAILED.into(), |error| {
                error.localizedDescription().to_string()
            })),
        }
    }
}
