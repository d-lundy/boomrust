//! Finds text in a picture with Apple's Vision. It works offline.

use objc2::{AnyThread, rc::Retained};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};

use crate::core::picture::Picture;

/// The text in the picture, one line per line. Takes up to a few seconds, so call it from
/// a background thread.
pub fn recognize(picture: &Picture) -> Result<String, String> {
    objc2::rc::autoreleasepool(|_| {
        let image = to_image(picture).ok_or("The picture could not be prepared.")?;
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        request.setAutomaticallyDetectsLanguage(true);
        // SAFETY: there are no options.
        let handler = unsafe {
            VNImageRequestHandler::initWithCGImage_options(
                VNImageRequestHandler::alloc(),
                &image,
                &NSDictionary::new(),
            )
        };
        let requests: Retained<NSArray<VNRequest>> = NSArray::from_slice(&[&**request]);
        handler
            .performRequests_error(&requests)
            .map_err(|error| error.localizedDescription().to_string())?;
        let lines: Vec<String> = request
            .results()
            .iter()
            .flatten()
            .filter_map(|line| line.topCandidates(1).firstObject())
            .map(|text| text.string().to_string())
            .collect();
        Ok(lines.join("\n"))
    })
}

fn to_image(picture: &Picture) -> Option<CFRetained<CGImage>> {
    let (width, height) = picture.size();
    let data = CFData::from_bytes(picture.rgba());
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    // SAFETY: the data has exactly the size described here.
    unsafe {
        CGImage::new(
            width as usize,
            height as usize,
            8,
            32,
            width as usize * 4,
            CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).as_deref(),
            CGBitmapInfo(CGImageAlphaInfo::Last.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::{
            document::{Document, Shape},
            geometry::point,
            render::{Renderer, TextEngine},
        },
        platform::text::SystemText,
    };

    #[test]
    fn text_drawn_by_boomrust_is_recognized() {
        let white = Picture::new(700, 200, vec![255; 700 * 200 * 4]).unwrap();
        let mut document = Document::new(white);
        let text = "Invoice 4711\nThank you";
        let shape = Shape::Text {
            at: point(20.0, 20.0),
            text: text.into(),
            size: SystemText.measure(text, 48.0, &Default::default()),
            turned: Default::default(),
            font: Default::default(),
        };
        document.add(shape, [0; 3], 48.0);
        let picture = Renderer::default().export(&document, &SystemText);
        assert_eq!(recognize(&picture).unwrap(), text);
    }

    #[test]
    fn a_blank_picture_has_no_text() {
        let blank = Picture::new(100, 100, vec![255; 40_000]).unwrap();
        assert_eq!(recognize(&blank).unwrap(), "");
    }
}
