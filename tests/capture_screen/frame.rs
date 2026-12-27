//! Records with the frame around the area, at several scales, and looks at every pixel of the videos
//! and of the screen.

use std::{
    io::{BufRead, BufReader},
    process::Stdio,
};

use boomrust::core::recording::FRAME_COLOR;
use x11rb::protocol::{Event, xproto::ChangeWindowAttributesAux};

use super::*;

#[path = "../recording_frame/check.rs"]
mod check;
use check::{Frame, GREEN};

/// A green window over the whole screen, which tells of clicks.
struct Green {
    x11: X11,
    board: Board,
}

impl Green {
    fn cover() -> Self {
        let x11 = X11::connect().unwrap();
        // A little larger, because some desktops soften the edges of windows that they enlarge.
        let area = around(x11.desktop());
        let mut board = Board::new(&x11, area, true, EventMask::BUTTON_PRESS).unwrap();
        hide_pointer(&x11, board.window);
        let [r, g, b] = GREEN;
        // X11 fills what the frame had covered.
        let look =
            ChangeWindowAttributesAux::new().background_pixel(u32::from_be_bytes([0, r, g, b]));
        x11.connection
            .change_window_attributes(board.window, &look)
            .unwrap();
        x11.connection.map_window(board.window).unwrap();
        let frame = board.frame();
        frame.pixels.fill(u32::from_be_bytes([255, r, g, b]));
        let all = frame.area();
        board.show(&x11, &[all]).unwrap();
        x11.finish().unwrap();
        let green = Self { x11, board };
        wait_until("the green window", || green.is_alone());
        green
    }

    fn is_alone(&self) -> bool {
        let far = |pixel: &u32| difference(*pixel, GREEN);
        picture_now().pixels.iter().map(far).max() < Some(4)
    }

    fn was_clicked(&self) -> bool {
        let soon = Instant::now() + Duration::from_millis(500);
        while let Some(event) = self.x11.next_event(soon).unwrap() {
            if matches!(event, Event::ButtonPress(_)) {
                return true;
            }
        }
        false
    }
}

impl Drop for Green {
    fn drop(&mut self) {
        let _ = self.x11.connection.destroy_window(self.board.window);
        let _ = self.x11.finish();
    }
}

fn around(area: PointRect) -> PointRect {
    const MORE: f64 = 16.0;
    PointRect {
        x: area.x - MORE,
        y: area.y - MORE,
        width: area.width + 2.0 * MORE,
        height: area.height + 2.0 * MORE,
    }
}

fn difference(pixel: u32, color: [u8; 3]) -> u8 {
    let [_, r, g, b] = pixel.to_be_bytes();
    let parts = [r, g, b].into_iter().zip(color);
    parts.map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0)
}

/// Changes how large the desktop shows everything. Returns false if it can't.
fn set_scale(x11: &X11, scale: f64) -> bool {
    let run = |program: &str, arguments: &[&str]| {
        let output = Command::new(program).args(arguments).output();
        output.is_ok_and(|output| {
            let said = String::from_utf8_lossy(&output.stderr);
            println!("  {program}: {} {said}", output.status);
            output.status.success()
        })
    };
    let is_done = if !has_wayland() {
        let text = format!("Xft.dpi:\t{}\n", scale * 96.0);
        let (root, kind) = (x11.screen.root, AtomEnum::STRING);
        let name = AtomEnum::RESOURCE_MANAGER;
        x11.connection
            .change_property8(PropMode::REPLACE, root, name, kind, text.as_bytes())
            .unwrap();
        x11.finish().unwrap();
        true
    } else if is_kde() {
        run("kscreen-doctor", &[&format!("output.1.scale.{scale}")])
    } else {
        let folder = std::env::var("XDG_RUNTIME_DIR").unwrap();
        let mut files = std::fs::read_dir(folder).unwrap().flatten();
        let socket = files.find(|file| file.file_name().to_string_lossy().starts_with("sway-ipc"));
        let socket = socket.unwrap().path();
        let command = format!("output HEADLESS-1 scale {scale}");
        run("swaymsg", &["-s", socket.to_str().unwrap(), &command])
    };
    sleep(Duration::from_secs(1));
    is_done
}

/// The first display's name and size in pixels.
fn display() -> (String, (u32, u32)) {
    if has_wayland() {
        let mut wayland = Wayland::connect().unwrap();
        let shot = wayland::shots(&mut wayland, false).unwrap().remove(0);
        return (shot.display.name.clone(), shot.pixels());
    }
    let shot = X11::connect().unwrap().capture(false).unwrap();
    (shot.display.name.clone(), shot.pixels())
}

/// Looks for the frame just outside of each side, and checks that nothing of it is inside.
/// Returns a place on it.
fn look_at_screen(area: PixelRect, scale: f64, name: &str) -> Option<(i16, i16)> {
    let now = picture_now();
    let (width, height) = (now.width as i64, now.height as i64);
    let at = |x: i64, y: i64| now.pixels[(y * width + x) as usize];
    let (left, top) = (i64::from(area.x), i64::from(area.y));
    let (right, bottom) = (
        left + i64::from(area.width & !1),
        top + i64::from(area.height & !1),
    );
    for y in top..bottom {
        for x in left..right {
            if difference(at(x, y), GREEN) >= 4 {
                keep(&now, "failed");
                let color = at(x, y);
                panic!("{name}: {color:x} is over the area, at {x}, {y}");
            }
        }
    }
    let far = (5.0 * scale).ceil() as i64 + 2;
    let middle = (i64::midpoint(left, right), i64::midpoint(top, bottom));
    let mut found = None;
    for (side, start, step) in [
        ("left", (left - 1, middle.1), (-1, 0)),
        ("right", (right, middle.1), (1, 0)),
        ("top", (middle.0, top - 1), (0, -1)),
        ("bottom", (middle.0, bottom), (0, 1)),
    ] {
        let places = (0..far).map(|n| (start.0 + step.0 * n, start.1 + step.1 * n));
        let places: Vec<_> = places
            .filter(|(x, y)| (0..width).contains(x) && (0..height).contains(y))
            .collect();
        // At the edge of the display, there is no room for this side.
        if places.len() < far as usize {
            continue;
        }
        // Between two scales, the white line can be mixed with the blue one.
        let near = |color, close| {
            let mut places = places.iter();
            places.position(|(x, y)| difference(at(*x, *y), color) < close)
        };
        let (blue, white) = (near(FRAME_COLOR, 12), near([255; 3], 90));
        let (Some(blue), Some(white)) = (blue, white) else {
            keep(&now, "failed");
            panic!("{name}: no frame at the {side}");
        };
        assert!(blue >= 1 && blue < white, "{name}, {side}: {blue}, {white}");
        found = Some(places[blue]);
    }
    found.map(|(x, y)| (x as i16, y as i16))
}

pub fn test(desktop: &Desktop, program: &Program) {
    if is_slow_to_look() {
        println!("skipped: the frame, because GNOME lets no program place one");
        return;
    }
    let x11 = X11::connect().unwrap();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        if scale != 1.0 && !set_scale(&x11, scale) {
            println!(
                "skipped: the frame at {}%, which this desktop refuses",
                scale * 100.0
            );
            continue;
        }
        at_scale(desktop, program, scale);
        println!("ok: no video shows the frame at {}%", scale * 100.0);
    }
    set_scale(&x11, 1.0);
    wait_until("the free screen", || desktop.is_free());
}

fn at_scale(desktop: &Desktop, program: &Program, scale: f64) {
    let green = Green::cover();
    let (name, (across, down)) = display();
    let at = |x, y, width, height| PixelRect {
        x,
        y,
        width,
        height,
    };
    for (what, area) in [
        ("odd place and size", at(301, 203, 341, 227)),
        ("even place and size", at(300, 200, 340, 226)),
        ("tiny", at(411, 307, 67, 65)),
        ("top left corner", at(0, 0, 301, 201)),
        (
            "bottom right corner",
            at(across - 301, down - 201, 301, 201),
        ),
        ("the whole display", at(0, 0, across, down)),
    ] {
        let what = format!("{what}, {}%", scale * 100.0);
        let PixelRect {
            x,
            y,
            width,
            height,
        } = area;
        let order = format!("silent {name} 0 0 true {across} {down} {x} {y} {width} {height}");
        let file = program.folder.path().join("frame.mp4");
        let mut recorder = Command::new(super::super::program())
            .args(["--record", &order])
            .arg(&file)
            .env("BOOMRUST_DATA", program.folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(recorder.stdout.take().unwrap()).lines();
        assert_eq!(said.next().unwrap().unwrap(), "started");
        sleep(Duration::from_millis(1000));
        if let Some(place) = look_at_screen(area, scale, &what)
            // The hands count in the desktop's units.
            && scale == 1.0
        {
            desktop.click(place);
            assert!(green.was_clicked(), "{what}: a click hit the frame");
            desktop.move_to((60, 700));
        }
        drop(recorder.stdin.take());
        assert_eq!(said.next().unwrap().unwrap(), "ended");
        // The screen may need a moment to show it.
        let soon = Instant::now() + Duration::from_secs(2);
        while !green.is_alone() {
            if Instant::now() > soon {
                keep(&picture_now(), "failed");
                panic!("{what}: the frame is still there");
            }
        }
        recorder.wait().unwrap();
        let size = ((width & !1) as usize, (height & !1) as usize);
        let frames = frames(&file, size);
        assert!(!frames.is_empty());
        for frame in frames.iter().step_by(5).chain(frames.last()) {
            let pixels = frame.as_chunks::<3>().0.iter();
            let frame = Frame {
                width: size.0,
                height: size.1,
                pixels: pixels.map(|&[r, g, b]| [r, g, b, 255]).collect(),
            };
            frame.is_clean(&what);
        }
        std::fs::remove_file(file).unwrap();
    }
}
