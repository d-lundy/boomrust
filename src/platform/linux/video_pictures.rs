//! Pictures from a video, for the window that trims one. The system's GStreamer reads them.

use std::path::Path;

use super::gstreamer::Pipeline;
use crate::core::{picture::Picture, trim::Time};

pub struct Video {
    pipeline: Pipeline,
    longest: u32,
}

impl Video {
    /// The pictures are at most about `longest` pixels wide and high.
    pub fn open(path: &Path, longest: u32) -> Result<Self, String> {
        // It takes the decoder that is there, also one of the graphics card. Nothing here is from the
        // "bad" plug-ins, which many computers don't have.
        let pipeline = Pipeline::new(
            "filesrc name=file ! qtdemux name=parts parts.video_0 ! decodebin ! videoconvert \
             ! video/x-raw,format=RGBA ! fakesink name=end sync=false",
        )
        .map_err(advice)?;
        pipeline.set(
            "file",
            "location",
            path.to_str().ok_or("This path has unusual letters.")?,
        );
        pipeline.pause().map_err(advice)?;
        Ok(Self { pipeline, longest })
    }

    /// What the video shows at this time.
    pub fn picture(&mut self, at: Time) -> Result<Picture, String> {
        self.pipeline.go_to(at.max(0) as u64)?;
        Ok(self.pipeline.picture("end")?.smaller(self.longest))
    }
}

fn advice(reason: String) -> String {
    format!(
        "To see the pictures, install a decoder for H.264, such as gstreamer1.0-libav or \
         gst-libav. {reason}"
    )
}
