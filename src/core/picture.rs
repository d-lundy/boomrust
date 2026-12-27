//! A picture in memory: sRGB, 8 bits per channel, alpha not multiplied in.

use super::geometry::Area;

/// Large enough for several 8K displays side by side, small enough to stay in memory.
pub const MAX_PIXELS: u64 = 100_000_000;
pub const MAX_SIDE: u32 = 32_768;

#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({} x {})", self.width, self.height)
    }
}

/// The number of bytes in a picture of this size, or a message if boomrust does not take it.
pub fn byte_size(width: u32, height: u32) -> Result<usize, String> {
    if width == 0 || height == 0 {
        return Err("The picture is empty.".into());
    }
    if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(format!(
            "The picture is too large ({width} × {height} pixels)."
        ));
    }
    Ok(width as usize * height as usize * 4)
}

impl Picture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        if byte_size(width, height)? != rgba.len() {
            return Err("The picture's data does not match its size.".into());
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn area(&self) -> Area {
        Area::of_size(self.width, self.height)
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    /// The pixels of `area`. What lies outside the picture is clear.
    pub fn part(&self, area: Area) -> Vec<u8> {
        let row = area.width() as usize * 4;
        let mut out = Vec::with_capacity(row * area.height() as usize);
        let inside = area.intersect(self.area());
        for y in area.top..area.bottom {
            let end = out.len() + row;
            if !inside.is_empty() && (inside.top..inside.bottom).contains(&y) {
                let before = (inside.left - area.left) as usize * 4;
                out.resize(end - row + before, 0);
                let start = (y as usize * self.width as usize + inside.left as usize) * 4;
                out.extend_from_slice(&self.rgba[start..start + inside.width() as usize * 4]);
            }
            out.resize(end, 0);
        }
        out
    }
}
