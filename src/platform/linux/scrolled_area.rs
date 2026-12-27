//! Pictures of an area, for `boomrust --scroll`. They come from the same place as those of a recording,
//! because Wayland gives no single ones without asking each time.

use std::time::{Duration, Instant};

use super::{
    gstreamer::{News, Pipeline},
    recorder::{self, Order},
    recording_frame::RecordingFrame,
    screencast::{self, Cast},
    system,
};
use crate::core::picture::Picture;

/// Until the desktop has sent the first picture.
const LONGEST: Duration = Duration::from_secs(10);

pub struct Source {
    pipeline: Pipeline,
    frame: Option<RecordingFrame>,
    order: Order,
    has_begun: bool,
    _cast: Option<Cast>,
}

impl Source {
    /// `line` is from `Order::to_line`. `None` if the user decided against it when the desktop asked.
    pub fn open(line: &str) -> Result<Option<Self>, String> {
        let order = Order::from_line(line).ok_or("It got a wrong order.")?;
        let is_wayland = system::has_wayland();
        if let Some(reason) = recorder::what_is_missing_to_look(is_wayland) {
            return Err(reason);
        }
        let cast = if is_wayland {
            let Some(cast) = screencast::ask(&order.display, order.place, order.is_only, false)?
            else {
                return Ok(None);
            };
            Some(cast)
        } else {
            None
        };
        // The end must not wait for the first picture, see `Pipeline::stamp`.
        let mut pipeline = Pipeline::new(&format!(
            "{} ! videocrop name=crop ! videoconvert ! video/x-raw,format=RGBA \
             ! fakesink name=end sync=false async=false",
            recorder::screen(&order, order.size(), cast.as_ref(), false)
        ))?;
        let edges = order.clone();
        let is_whole = cast.is_some();
        pipeline.watch(
            "crop",
            move |width, height| {
                if is_whole {
                    edges.edges(width, height)
                } else {
                    [0; 4]
                }
            },
            || (),
        );
        pipeline.stamp("screen");
        pipeline.play();
        Ok(Some(Self {
            pipeline,
            frame: None,
            order,
            has_begun: false,
            _cast: cast,
        }))
    }

    pub fn picture(&mut self) -> Result<Picture, String> {
        let begin = Instant::now();
        loop {
            if let Some(News::Failed(reason)) = self.pipeline.news(Duration::ZERO) {
                return Err(reason);
            }
            // The user can also end it with the desktop's own button.
            if screencast::has_ended() {
                return Err("The desktop ended it.".into());
            }
            match self.pipeline.picture("end") {
                Ok(picture) => {
                    if !self.has_begun {
                        self.frame = RecordingFrame::show(&self.order);
                        self.has_begun = true;
                    } else if self.frame.as_mut().is_some_and(|frame| !frame.is_right()) {
                        self.frame = None;
                    }
                    return Ok(picture);
                }
                Err(reason) if self.has_begun => return Err(reason),
                Err(_) if begin.elapsed() > LONGEST => {
                    return Err("The desktop sent no pictures.".into());
                }
                Err(_) => std::thread::sleep(Duration::from_millis(30)),
            }
        }
    }
}
