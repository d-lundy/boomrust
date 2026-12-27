//! Pictures of an area, for `boomrust --scroll`.

use windows::Win32::Graphics::Gdi::HMONITOR;

use super::capture;
use crate::core::{picture::Picture, recording::Recording, selection::PointRect};

pub struct Source {
    area: PointRect,
    pixels: (u32, u32),
}

impl Source {
    /// `line` is from `Recording::area_line`.
    pub fn open(line: &str) -> Result<Option<Self>, String> {
        let what = Recording::from_area_line(line).ok_or("It got a wrong order.")?;
        let monitor = HMONITOR(what.display as usize as *mut _);
        let display = capture::display_of(monitor).ok_or("This display is gone.")?;
        Ok(Some(Self {
            area: PointRect {
                x: display.area.x + what.left,
                y: display.area.y + what.top,
                width: what.width,
                height: what.height,
            },
            pixels: what.pixels,
        }))
    }

    pub fn picture(&mut self) -> Result<Picture, String> {
        capture::take_area(self.area, self.pixels)
    }
}
