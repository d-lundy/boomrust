use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use boomrust::{
    core::{recording::Recording, selection::PixelRect},
    platform::{MainThread, capture, main_thread, recording_frame::RecordingFrame},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateSolidBrush, DIB_RGB_COLORS, GdiFlush, GetDC,
            MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, ReleaseDC, SetDIBitsToDevice,
        },
        Media::MediaFoundation::{
            IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
            MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_VERSION, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL,
            MFMediaType_Video, MFSTARTUP_FULL, MFStartup, MFVideoArea, MFVideoFormat_RGB32,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE,
                GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsWindow,
                IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNA,
                SetCursorPos, SetWindowDisplayAffinity, ShowWindow, TranslateMessage, WDA_NONE,
                WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
                WindowFromPoint,
            },
        },
    },
    core::{HSTRING, w},
};

use super::{
    check::{Frame, GREEN},
    scroll,
    trim::cut,
};

pub fn main() {
    // SAFETY: the first call that has to do with windows.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mt = main_thread();
    // SAFETY: plain values.
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let screen = capture::display_of(monitor).expect("a display").area;
    let display = monitor.0 as usize as u32;
    let (across, down) = (screen.width as u32, screen.height as u32);
    let green = Green::cover(across as i32, down as i32);
    // The videos show the pointer, so it goes where none of them looks.
    // SAFETY: plain values.
    let _ = unsafe { SetCursorPos(60, down as i32 - 100) };
    wait(Duration::from_millis(300));

    let at = |x, y, width, height| PixelRect {
        x,
        y,
        width,
        height,
    };
    let order = |area| Recording::new(display, area, 1.0);
    let whole = RecordingFrame::show(mt, &order(at(0, 0, across, down)));
    assert!(whole.expect("the display is there").windows().is_empty());
    println!("ok: a whole display has no frame");
    // Windows shows messages of its own for some seconds, mostly soon after its start.
    for _ in 0..30 {
        if green.above(across as i32, down as i32).is_none() {
            break;
        }
        wait(Duration::from_secs(1));
    }
    if let Some(above) = green.above(across as i32, down as i32) {
        // Fine on a PC in use, but GitHub's must run everything.
        assert!(
            std::env::var_os("CI").is_none(),
            "{above} is above the test"
        );
        println!("SKIPPED: the rest, because Windows shows something else above this test");
        return;
    }
    lets_everything_through(mt, &order(at(301, 203, 341, 227)), &green);
    println!("ok: clicks go through the frame, it never gets the keyboard, and it goes away");
    let gone = Recording {
        display: u32::MAX,
        ..order(at(301, 203, 341, 227))
    };
    assert!(RecordingFrame::show(mt, &gone).is_none());
    println!("ok: a display that is gone has no frame");

    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("test.mp4");
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for (name, area) in [
            ("odd place and size", at(301, 203, 341, 227)),
            ("even place and size", at(300, 200, 340, 226)),
            ("tiny", at(411, 307, 67, 65)),
            ("top left corner", at(0, 0, 301, 201)),
            (
                "bottom right corner",
                at(across - 301, down - 201, 301, 201),
            ),
            ("one pixel from the edge", at(1, 1, 301, 201)),
        ] {
            let what = order(area);
            let name = format!("{name}, {}%", scale * 100.0);
            // Even without the promise of Windows to leave the frame out.
            for hides in [true, false] {
                for picture in record(mt, &what, scale, &what, hides, false, &file) {
                    let size = (picture.width as u32, picture.height as u32);
                    assert_eq!(size, what.pixels);
                    picture.is_clean(&name);
                }
            }
        }
    }
    // The same with a video that is larger than the framed area.
    let (framed, around) = (order(at(300, 200, 340, 226)), order(at(280, 180, 380, 266)));
    for picture in record(mt, &framed, 2.0, &around, true, false, &file) {
        picture.is_clean("with its surroundings");
    }
    // Now it has to show the frame, or the checks above would say nothing.
    for picture in record(mt, &framed, 2.0, &around, false, false, &file) {
        picture.has_frame("with its surroundings", 20);
    }
    println!("ok: no video shows the frame");

    let old = record(mt, &framed, 2.0, &framed, true, true, &file);
    let (new, length) = cut(&file);
    let new = pictures(&new).expect("Windows reads a trimmed video");
    let size = |picture: &Frame| (picture.width, picture.height);
    assert_eq!(size(&new[0]), size(&old[0]));
    // Every tenth of 30 a second.
    let wanted = (length * 3.0).ceil() as usize;
    assert!(new.len().abs_diff(wanted) <= 1, "{} of {wanted}", new.len());
    println!("ok: Windows plays a video that was trimmed to {length:.1} s");

    let page = order(at(300, 200, 500, 300));
    scroll::check(&page, |place| green.show_page((300, 200, 500, 300), place));
}

fn lets_everything_through(mt: MainThread, what: &Recording, green: &Green) {
    // SAFETY: Windows checks every handle, and writes one rectangle.
    unsafe {
        let active = GetForegroundWindow();
        let frame = RecordingFrame::show(mt, what).expect("the display is there");
        wait(Duration::from_millis(100));
        let windows = frame.windows().to_vec();
        assert_eq!(windows.len(), 4);
        for window in &windows {
            assert!(IsWindowVisible(*window).as_bool());
            let mut place = RECT::default();
            GetWindowRect(*window, &mut place).unwrap();
            let middle = POINT {
                x: i32::midpoint(place.left, place.right),
                y: i32::midpoint(place.top, place.bottom),
            };
            // Windows can show something of its own above all others for a moment. The frame is
            // never that: if it is what a click hits, waiting does not help.
            let mut hit = WindowFromPoint(middle);
            for _ in 0..30 {
                if hit == green.0 || windows.contains(&hit) {
                    break;
                }
                println!("in the way: {}", kind(hit));
                wait(Duration::from_secs(1));
                hit = WindowFromPoint(middle);
            }
            assert_eq!(hit, green.0, "a click would hit {}", kind(hit));
            // Neither in the taskbar nor in Alt+Tab.
            let style = GetWindowLongW(*window, GWL_EXSTYLE) as u32;
            let quiet = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0;
            assert_eq!(style & quiet, quiet);
        }
        assert_eq!(GetForegroundWindow(), active);
        drop(frame);
        assert!(windows.iter().all(|w| !IsWindow(Some(*w)).as_bool()));
    }
}

/// Records for a moment, with the frame around `framed`, and gives every tenth picture.
fn record(
    mt: MainThread,
    framed: &Recording,
    scale: f64,
    what: &Recording,
    hides: bool,
    is_long: bool,
    file: &Path,
) -> Vec<Frame> {
    let _ = std::fs::remove_file(file);
    let frame = RecordingFrame::with_scale(mt, framed, scale).expect("the display is there");
    if !hides {
        for window in frame.windows() {
            // SAFETY: a valid window of this process.
            unsafe { SetWindowDisplayAffinity(*window, WDA_NONE) }.unwrap();
        }
    }
    wait(Duration::from_millis(100));
    let (width, height) = what.pixels;
    let line = format!(
        "{} {} {} {width} {height} false false true",
        what.display, what.left, what.top
    );
    let mut recorder = Command::new(env!("CARGO_BIN_EXE_boomrust"))
        .args(["--record", &line])
        .arg(file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(recorder.stdout.take().unwrap()).lines();
    assert_eq!(said.next().unwrap().unwrap(), "started");
    if is_long {
        for step in 0..160 {
            let (x, y) = (what.left as i32 + step, what.top as i32 + 20);
            // SAFETY: plain values.
            let _ = unsafe { SetCursorPos(x, y) };
            wait(Duration::from_millis(50));
        }
    }
    wait(Duration::from_millis(400));
    drop(recorder.stdin.take());
    assert_eq!(said.next().unwrap().unwrap(), "ended");
    recorder.wait().unwrap();
    drop(frame);
    pictures(file).expect("Windows reads the video")
}

fn pictures(file: &Path) -> windows::core::Result<Vec<Frame>> {
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    // SAFETY: valid objects, and the values are the ones that Microsoft documents.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let mut options = None;
        MFCreateAttributes(&mut options, 1)?;
        let options = options.unwrap();
        options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader: IMFSourceReader =
            MFCreateSourceReaderFromURL(&HSTRING::from(file.as_os_str()), &options)?;
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &kind)?;
        let mut frames = Vec::new();
        for n in 0.. {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            let Some(sample) = sample else {
                break;
            };
            if n % 10 != 0 {
                continue;
            }
            // It can change with the first picture.
            let kind = reader.GetCurrentMediaType(VIDEO)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (across, down) = ((size >> 32) as usize, size as u32 as usize);
            let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE)? as i32;
            // Encoders work in blocks. This is the part that a player shows.
            let mut shown = MFVideoArea::default();
            let bytes = std::slice::from_raw_parts_mut(
                (&raw mut shown).cast::<u8>(),
                size_of::<MFVideoArea>(),
            );
            let (width, height) = match kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None) {
                Ok(()) => (shown.Area.cx as usize, shown.Area.cy as usize),
                Err(_) => (across, down),
            };
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut start, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut start, None, Some(&mut length))?;
            let bytes = std::slice::from_raw_parts(start, length as usize);
            let row = stride.unsigned_abs() as usize;
            let mut pixels = Vec::with_capacity(width * height);
            for y in 0..height {
                let y = if stride < 0 { down - 1 - y } else { y };
                let line = &bytes[y * row..][..width * 4];
                let colors = line.as_chunks::<4>().0;
                pixels.extend(colors.iter().map(|&[b, g, r, a]| [r, g, b, a]));
            }
            buffer.Unlock()?;
            frames.push(Frame {
                width,
                height,
                pixels,
            });
        }
        assert!(!frames.is_empty());
        Ok(frames)
    }
}

/// A window over the whole display.
struct Green(HWND);

impl Green {
    fn cover(width: i32, height: i32) -> Self {
        let [r, g, b] = GREEN.map(u32::from);
        let color = windows::Win32::Foundation::COLORREF(b << 16 | g << 8 | r);
        // SAFETY: the class is registered first, and all other values are plain.
        unsafe {
            let program = GetModuleHandleW(None).unwrap().into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: program,
                lpszClassName: w!("green"),
                hbrBackground: CreateSolidBrush(color),
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("green"),
                w!("Test"),
                WS_POPUP,
                0,
                0,
                width,
                height,
                None,
                None,
                Some(program),
                None,
            );
            let window = window.unwrap();
            let _ = ShowWindow(window, SW_SHOWNA);
            Self(window)
        }
    }
}

/// What kind of window this is, to find out whose it is.
fn kind(window: HWND) -> String {
    let mut name = [0; 256];
    // SAFETY: Windows checks the handle, and the buffer knows its length.
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

impl Green {
    /// Windows shows some of its own pages above everything.
    /// The kind of a window that covers this one, if there is one.
    fn above(&self, across: i32, down: i32) -> Option<String> {
        let places = [
            (5, 5),
            (470, 310),
            (across / 2, down / 2),
            (across - 5, down - 5),
        ];
        places.into_iter().find_map(|(x, y)| {
            // SAFETY: plain values.
            let window = unsafe { WindowFromPoint(POINT { x, y }) };
            (window != self.0).then(|| kind(window))
        })
    }
}

impl Green {
    /// Paints a part of the page into this area.
    fn show_page(&self, (left, top, width, height): (i32, i32, i32, i32), place: usize) {
        let mut pixels = Vec::new();
        for y in 0..height as usize {
            for x in 0..width as usize {
                let [r, g, b] = scroll::page(x, y + place);
                pixels.extend([b, g, r, 255]);
            }
        }
        let look = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // The first row is the top one.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let (across, down) = (width as u32, height as u32);
        // SAFETY: `pixels` has as many bytes as `look` says, and the drawing context is given back.
        unsafe {
            let window = GetDC(Some(self.0));
            let rows = SetDIBitsToDevice(
                window,
                left,
                top,
                across,
                down,
                0,
                0,
                0,
                down,
                pixels.as_ptr().cast(),
                &look,
                DIB_RGB_COLORS,
            );
            assert_eq!(rows, height);
            ReleaseDC(Some(self.0), window);
            let _ = GdiFlush();
        }
    }
}

impl Drop for Green {
    fn drop(&mut self) {
        // SAFETY: only this owns the window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

extern "system" fn on_message(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes on exactly what arrived.
    unsafe { DefWindowProcW(window, what, w, l) }
}

fn wait(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        let mut message = MSG::default();
        // SAFETY: the usual loop, on the thread that has the windows.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
