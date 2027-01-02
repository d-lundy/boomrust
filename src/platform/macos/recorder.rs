//! Records a part of a display to a file, with the recorder that macOS has.
//!
//! macOS makes the video in a process of its own, so this adds almost no memory. It must run
//! in the menu bar process, because macOS serves only one process of an app at a time.

use std::path::Path;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_media::CMTime;
use objc2_foundation::{NSArray, NSError, NSString, NSURL};
use objc2_screen_capture_kit::{
    SCContentFilter, SCRecordingOutput, SCRecordingOutputConfiguration, SCRecordingOutputDelegate,
    SCStream, SCStreamConfiguration, SCStreamDelegate,
};

use super::capture;
use crate::core::recording::Recording;

const FRAMES_PER_SECOND: i32 = 30;

/// What happened to a recording. Arrives on the main thread.
pub enum News {
    /// The first frame was recorded.
    Started,
    /// The file is finished. If something went wrong, this says what.
    Ended(Option<String>),
}

/// The number is the one that `start` got.
type Tell = fn(u32, News);

pub struct Recorder {
    stream: Retained<SCStream>,
    // The stream does not keep these alive.
    _output: Retained<SCRecordingOutput>,
    _reporter: Retained<Reporter>,
}

impl Recorder {
    pub fn start(number: u32, what: &Recording, path: &Path, tell: Tell) -> Result<Self, String> {
        let display = capture::known_display(what.display)
            .ok_or("macOS did not give access to this display.")?;
        let path = path.to_str().ok_or("The recording has no usable path.")?;
        let reporter = Reporter::new(number, tell);
        // SAFETY: all objects are valid, and the types are the ones Apple documents.
        unsafe {
            let filter = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::new(),
            );
            let options = SCStreamConfiguration::new();
            options.setSourceRect(CGRect {
                origin: CGPoint {
                    x: what.left,
                    y: what.top,
                },
                size: CGSize {
                    width: what.width,
                    height: what.height,
                },
            });
            options.setWidth(what.pixels.0 as usize);
            options.setHeight(what.pixels.1 as usize);
            options.setMinimumFrameInterval(CMTime::new(1, FRAMES_PER_SECOND));
            options.setShowsCursor(what.pointer);
            options.setCapturesAudio(what.sound);
            // macOS asks for the permission the first time.
            options.setCaptureMicrophone(what.microphone);

            // The defaults are H.264 and MP4. Naming them would load all of AVFoundation, which
            // costs the menu bar process 2 MB from the start.
            let file = SCRecordingOutputConfiguration::new();
            file.setOutputURL(&NSURL::fileURLWithPath(&NSString::from_str(path)));
            let output = SCRecordingOutput::initWithConfiguration_delegate(
                SCRecordingOutput::alloc(),
                &file,
                ProtocolObject::from_ref(&*reporter),
            );
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &options,
                Some(ProtocolObject::from_ref(&*reporter)),
            );
            stream
                .addRecordingOutput_error(&output)
                .map_err(|error| describe(&error))?;
            let started = RcBlock::new(move |error: *mut NSError| {
                if let Some(error) = error.as_ref() {
                    report(number, tell, News::Ended(Some(describe(error))));
                }
            });
            stream.startCaptureWithCompletionHandler(Some(&started));
            Ok(Self {
                stream,
                _output: output,
                _reporter: reporter,
            })
        }
    }

    /// macOS finishes the file, and then the news arrives that the recording ended.
    pub fn stop(&self) {
        // SAFETY: a valid object. Errors arrive at the delegate too.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

/// Letting go of a recorder never leaves a stream running.
impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn report(number: u32, tell: Tell, news: News) {
    DispatchQueue::main().exec_async(move || tell(number, news));
}

fn describe(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[ivars = (u32, Tell)]
    struct Reporter;

    unsafe impl NSObjectProtocol for Reporter {}

    unsafe impl SCRecordingOutputDelegate for Reporter {
        #[unsafe(method(recordingOutputDidStartRecording:))]
        fn started(&self, _: &SCRecordingOutput) {
            self.report(News::Started);
        }

        #[unsafe(method(recordingOutput:didFailWithError:))]
        fn failed(&self, _: &SCRecordingOutput, error: &NSError) {
            self.report(News::Ended(Some(describe(error))));
        }

        #[unsafe(method(recordingOutputDidFinishRecording:))]
        fn finished(&self, _: &SCRecordingOutput) {
            self.report(News::Ended(None));
        }
    }

    unsafe impl SCStreamDelegate for Reporter {
        // The user can also stop a recording in macOS's own menu. Then macOS finishes the file
        // and says so above. Anything else, such as a display that went away, is a problem.
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            const STOPPED_BY_USER: isize = -3817;
            if error.code() != STOPPED_BY_USER {
                self.report(News::Ended(Some(describe(error))));
            }
        }
    }
);

impl Reporter {
    fn new(number: u32, tell: Tell) -> Retained<Self> {
        let this = Self::alloc().set_ivars((number, tell));
        // SAFETY: NSObject's `init` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    fn report(&self, news: News) {
        let (number, tell) = *self.ivars();
        report(number, tell, news);
    }
}
