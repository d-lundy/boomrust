//! Reads the screen. Each desktop has its own way, and the portal is the one they share.

use std::{collections::HashMap, fs::File, io::Read, os::fd::OwnedFd};

use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{wl_output::Transform, wl_shm::Format},
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};
use zbus::Variant;

use super::{ONCE, Output, State, Wayland, failed, silent};
use crate::{
    core::{files, picture::byte_size},
    platform::linux::{
        bus::{self, Answer, Results},
        canvas::{Canvas, convert},
        capture::{Shot, cut_out},
        system, timing,
    },
};

/// What a desktop with wlroots' protocols says about the picture it is asked for.
#[derive(Default)]
pub struct Copying {
    /// The kind of memory it wants: format, width, height and bytes in a row.
    wanted: Option<(Format, u32, u32, u32)>,
    has_said_all: bool,
    is_upside_down: bool,
    is_done: Option<bool>,
}

/// Freezes all displays.
pub fn shots(wayland: &mut Wayland, with_pointer: bool) -> Result<Vec<Shot>, String> {
    let pictures = if wayland.has("zwlr_screencopy_manager_v1") {
        from_wlroots(wayland, with_pointer)?
    } else {
        match from_kwin(&wayland.state.outputs, with_pointer) {
            Ok(pictures) => pictures,
            // This is another desktop, or KDE does not know boomrust because it was not installed.
            Err(reason) => {
                if system::desktop_is("KDE") {
                    eprintln!("KDE gives no picture itself: {reason}");
                }
                from_portal(wayland)?
            }
        }
    };
    let outputs = wayland.state.outputs.iter();
    let shots = outputs.zip(pictures).map(|(output, picture)| {
        let mut display = output.display.clone();
        display.scale = f64::from(picture.width) / display.area.width;
        Shot {
            display,
            picture,
            windows: Vec::new(),
        }
    });
    Ok(shots.collect())
}

/// Where red, green and blue are in the numbers of a format.
fn masks(format: Format) -> Option<[u32; 3]> {
    Some(match format {
        Format::Argb8888 | Format::Xrgb8888 => [0x00ff_0000, 0xff00, 0xff],
        Format::Abgr8888 | Format::Xbgr8888 => [0xff, 0xff00, 0x00ff_0000],
        Format::Argb2101010 | Format::Xrgb2101010 => [0x3ff << 20, 0x3ff << 10, 0x3ff],
        Format::Abgr2101010 | Format::Xbgr2101010 => [0x3ff, 0x3ff << 10, 0x3ff << 20],
        _ => return None,
    })
}

fn from_wlroots(wayland: &mut Wayland, with_pointer: bool) -> Result<Vec<Canvas>, String> {
    let handle = wayland.queue.handle();
    let manager: ZwlrScreencopyManagerV1 =
        wayland.globals.bind(&handle, 1..=3, ()).map_err(failed)?;
    let mut pictures = Vec::new();
    for at in 0..wayland.state.outputs.len() {
        wayland.state.copying = Copying::default();
        let output = &wayland.state.outputs[at];
        let turn = output.turn;
        let frame = manager.capture_output(i32::from(with_pointer), &output.proxy, &handle, ());
        let is_new = frame.version() >= 3;
        wayland.wait_for(|state| {
            let copying = &state.copying;
            let has_all = copying.has_said_all || (!is_new && copying.wanted.is_some());
            has_all || copying.is_done.is_some()
        })?;
        let Some((format, width, height, stride)) = wayland.state.copying.wanted else {
            return Err("The screen has no colors that boomrust knows.".into());
        };
        let mut copy = wayland.picture((width, height), stride / 4, format, ONCE)?;
        frame.copy(&copy.buffer);
        wayland.wait_for(|state| state.copying.is_done.is_some())?;
        frame.destroy();
        if wayland.state.copying.is_done != Some(true) {
            return Err("The desktop refused to give the picture of the screen.".into());
        }
        let mut canvas = Canvas::new(width, height)?;
        let masks = masks(format).unwrap_or_default();
        let rows = copy.memory.pixels().chunks_exact(stride as usize / 4);
        let to = canvas.pixels.chunks_exact_mut(width as usize);
        if wayland.state.copying.is_upside_down {
            to.rev()
                .zip(rows)
                .for_each(|(to, from)| convert(from, to, masks));
        } else {
            to.zip(rows).for_each(|(to, from)| convert(from, to, masks));
        }
        pictures.push(turned_back(canvas, turn)?);
    }
    manager.destroy();
    Ok(pictures)
}

/// The pixels of a screen that stands on its side come as its hardware has them. This turns them
/// so that up is up again.
fn turned_back(from: Canvas, turn: Transform) -> Result<Canvas, String> {
    let (width, height) = (from.width, from.height);
    let is_on_side = matches!(
        turn,
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
    );
    if turn == Transform::Normal {
        return Ok(from);
    }
    let (w, h) = match is_on_side {
        true => (height, width),
        false => (width, height),
    };
    let mut to = Canvas::new(w as u32, h as u32)?;
    for (n, pixel) in (0..).zip(&mut to.pixels) {
        let (x, y) = (n % w, n / w);
        // Where this pixel is in the memory of the screen.
        let (x, y) = match turn {
            Transform::_90 => (y, height - 1 - x),
            Transform::_180 => (width - 1 - x, height - 1 - y),
            Transform::_270 => (width - 1 - y, x),
            Transform::Flipped => (width - 1 - x, y),
            Transform::Flipped90 => (y, x),
            Transform::Flipped180 => (x, height - 1 - y),
            Transform::Flipped270 => (width - 1 - y, height - 1 - x),
            _ => (x, y),
        };
        *pixel = from.row(y)[x as usize];
    }
    Ok(to)
}

/// KDE gives each display with its own pixels, to programs whose `.desktop` file asks for that.
pub fn from_kwin(outputs: &[Output], with_pointer: bool) -> Result<Vec<Canvas>, String> {
    const NAME: &str = "org.kde.KWin";
    const INTERFACE: &str = "org.kde.KWin.ScreenShot2";
    let capture = |output: &Output| {
        let (mut reader, writer) = std::io::pipe().map_err(|error| files::reason(&error))?;
        // The desktop writes while boomrust still waits for its answer.
        let bytes = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).map(|_| bytes)
        });
        let mut options: HashMap<&str, Variant> = HashMap::new();
        options.insert("include-cursor", with_pointer.into());
        options.insert("native-resolution", true.into());
        // Since 6.6, KWin would leave out the windows of the program that asks.
        options.insert("hide-caller-windows", false.into());
        let body = (
            output.display.name.as_str(),
            options,
            zbus::Fd::from(OwnedFd::from(writer)),
        );
        let path = "/org/kde/KWin/ScreenShot2";
        let answer = bus::call(NAME, path, INTERFACE, "CaptureScreen", &body);
        timing::mark("KWin answered");
        // Else the thread would wait for boomrust itself.
        drop(body);
        let answer = answer.map_err(|error| error.to_string())?;
        let results: Results = answer.body().deserialize().map_err(failed)?;
        let number = |name: &str| {
            let value = results.get(name)?.try_clone().ok()?;
            u32::try_from(value).ok()
        };
        let sides = ["width", "height", "stride", "format"].map(number);
        let [Some(width), Some(height), Some(stride), Some(format)] = sides else {
            return Err("KDE sent no picture.".to_owned());
        };
        // Qt's numbers for the formats with 8 bits in the usual order.
        if !(4..=6).contains(&format) || stride < width * 4 {
            return Err("The screen has no colors that boomrust knows.".into());
        }
        let bytes = bytes.join().map_err(|_| "KDE sent no picture.")?;
        let bytes = bytes.map_err(|error| files::reason(&error))?;
        timing::mark("KWin sent it");
        from_rows(&bytes, (width, height), stride as usize)
    };
    outputs.iter().map(capture).collect()
}

fn from_rows(bytes: &[u8], (width, height): (u32, u32), stride: usize) -> Result<Canvas, String> {
    byte_size(width, height)?;
    if bytes.len() < stride * height as usize {
        return Err("The desktop sent only a part of the picture.".into());
    }
    let mut canvas = Canvas::new(width, height)?;
    let rows = bytes.chunks_exact(stride);
    for (to, from) in canvas.pixels.chunks_exact_mut(width as usize).zip(rows) {
        for (to, from) in to.iter_mut().zip(from.as_chunks::<4>().0) {
            *to = u32::from_le_bytes(*from) | 0xff00_0000;
        }
    }
    Ok(canvas)
}

/// Lets the desktop ask the user whether boomrust may see the screen.
pub fn ask_portal() {
    let _ = picture_from_portal();
}

/// The file with a picture of all displays, which is gone afterwards.
fn picture_from_portal() -> Result<Vec<u8>, String> {
    let options = HashMap::from([("interactive", false.into())]);
    let answer = bus::ask_portal("Screenshot", "Screenshot", options, |options| ("", options));
    let mut results = match answer {
        Ok(Answer::Yes(results)) => results,
        Ok(_) => {
            return Err(
                "The desktop does not let boomrust see the screen. Open boomrust's \
                        settings to allow it."
                    .into(),
            );
        }
        Err(_) => {
            return Err("This desktop has no way to capture the screen. It needs \
                        xdg-desktop-portal with a backend for this desktop."
                .into());
        }
    };
    let none = "The desktop sent no picture.";
    let uri = results.remove("uri").ok_or(none)?;
    let path = String::try_from(uri)
        .ok()
        .and_then(|uri| bus::from_uri(&uri))
        .ok_or(none)?;
    let picture = File::open(&path).and_then(|mut file| {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map(|_| bytes)
    });
    // It is boomrust's own, and shows the whole screen, so it must not stay.
    let _ = std::fs::remove_file(&path);
    picture.map_err(|error| files::reason(&error))
}

fn from_portal(wayland: &Wayland) -> Result<Vec<Canvas>, String> {
    let picture = picture_from_portal()?;
    let all = Canvas::of(&files::decode(&picture)?);
    let desktop = wayland.desktop();
    let outputs = wayland.state.outputs.iter();
    outputs
        .map(|output| cut_out(&all, desktop, &output.display))
        .collect()
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_screencopy_frame_v1::Event;
        let copying = &mut state.copying;
        match event {
            Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } if copying.wanted.is_none() && masks(format).is_some() && stride >= width * 4 => {
                copying.wanted = Some((format, width, height, stride));
            }
            Event::BufferDone => copying.has_said_all = true,
            Event::Flags {
                flags: WEnum::Value(flags),
            } => copying.is_upside_down = flags.contains(Flags::YInvert),
            Event::Ready { .. } => copying.is_done = Some(true),
            Event::Failed => copying.is_done = Some(false),
            _ => {}
        }
    }
}

silent! {
    State:
    ZwlrScreencopyManagerV1, zwlr_screencopy_manager_v1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_on_its_side_is_turned_back() {
        // Up is a row of 1, 2, 3 over a row of 4, 5, 6.
        let up = [1, 2, 3, 4, 5, 6];
        let of = |width, pixels: &[u32]| Canvas {
            width,
            height: pixels.len() as i32 / width,
            pixels: pixels.to_vec(),
        };
        for (turn, width, pixels) in [
            (Transform::Normal, 3, [1, 2, 3, 4, 5, 6]),
            // Turned against the clock.
            (Transform::_90, 2, [3, 6, 2, 5, 1, 4]),
            (Transform::_180, 3, [6, 5, 4, 3, 2, 1]),
            (Transform::_270, 2, [4, 1, 5, 2, 6, 3]),
            (Transform::Flipped, 3, [3, 2, 1, 6, 5, 4]),
            // Mirrored, and then turned against the clock.
            (Transform::Flipped90, 2, [1, 4, 2, 5, 3, 6]),
            (Transform::Flipped180, 3, [4, 5, 6, 1, 2, 3]),
            (Transform::Flipped270, 2, [6, 3, 5, 2, 4, 1]),
        ] {
            let back = turned_back(of(width, &pixels), turn).unwrap();
            assert_eq!((back.width, &back.pixels[..]), (3, &up[..]), "{turn:?}");
        }
    }

    #[test]
    fn rows_may_have_space_at_their_end() {
        let bytes = [1, 2, 3, 0, 9, 9, 9, 9, 4, 5, 6, 0, 9, 9, 9, 9];
        let canvas = from_rows(&bytes, (1, 2), 8).unwrap();
        assert_eq!(canvas.pixels, [0xff03_0201, 0xff06_0504]);
        assert!(from_rows(&bytes, (1, 3), 8).is_err());
    }
}
