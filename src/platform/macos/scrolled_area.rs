//! Pictures of an area, for `boomrust --scroll`.

use std::{sync::mpsc, time::Duration};

use objc2_screen_capture_kit::SCDisplay;

use super::capture;
use crate::core::{picture::Picture, recording::Recording};

/// macOS usually needs less than a tenth of a second.
const LONGEST: Duration = Duration::from_secs(5);

pub struct Source {
    display: objc2::rc::Retained<SCDisplay>,
    what: Recording,
}

impl Source {
    /// `line` is from `Recording::area_line`.
    pub fn open(line: &str) -> Result<Option<Self>, String> {
        let what = Recording::from_area_line(line).ok_or("It got a wrong order.")?;
        let display = capture::find_display(what.display, LONGEST)?;
        Ok(Some(Self { display, what }))
    }

    pub fn picture(&mut self) -> Result<Picture, String> {
        let (sender, answer) = mpsc::channel();
        capture::take_area(&self.display, &self.what, move |picture| {
            let _ = sender.send(picture);
        });
        answer
            .recv_timeout(LONGEST)
            .map_err(|_| "macOS returned no picture.".to_string())?
    }
}
