//! Opens the real capture screen in a small window, on a made-up picture, and drives it with
//! messages, so the mouse and the keyboard stay free. Needs a desktop, and shows nothing private.
//!
//! `BOOMRUST_LOOK=<seconds>` keeps it open after each step, to look at it.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use boomrust::{
    core::{
        clip::Clip,
        color::ColorFormat,
        picture::Picture,
        selection::{PixelRect, PointRect},
        settings::Switch,
        shortcut::Then,
    },
    platform::{
        MainThread,
        awake::REASON,
        capture::{self, Display, Shot},
        capture_screen::{CaptureScreen, Options, Outcome},
        clipboard, dialog, front_window, main_thread,
        paint::Canvas,
        pin::{Pin, Wish},
    },
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::MapWindowPoints,
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_UNICODETEXT,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{
                GetFocus, SetKeyboardState, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_MENU,
                VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
            },
            WindowsAndMessaging::{
                BM_CLICK, CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW,
                GetClassNameW, GetClientRect, GetForegroundWindow, GetSystemMetrics,
                GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, MSG,
                PM_REMOVE, PeekMessageW, SM_CXSCREEN, SM_CYSCREEN, SendMessageW, TranslateMessage,
                WINDOW_EX_STYLE, WM_CLOSE, WM_DISPLAYCHANGE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
                WM_SYSKEYUP, WS_OVERLAPPEDWINDOW, WS_VISIBLE, WindowFromPoint,
            },
        },
    },
    core::{HSTRING, w},
};

const SIZE: (i32, i32) = (1400, 840);

/// The process that gets a click in the middle of the screen.
fn window_owner() -> u32 {
    let mut owner = 0;
    // SAFETY: no memory is involved but the number, which outlives the call.
    unsafe {
        let middle = POINT {
            x: GetSystemMetrics(SM_CXSCREEN) / 2,
            y: GetSystemMetrics(SM_CYSCREEN) / 2,
        };
        GetWindowThreadProcessId(WindowFromPoint(middle), Some(&mut owner));
    }
    owner
}

fn text_now() -> Option<String> {
    match clipboard::copied() {
        Clip::Text(text, _) => Some(text),
        _ => None,
    }
}

thread_local! {
    static OUTCOME: Cell<Option<Outcome>> = const { Cell::new(None) };
    /// How often the capture screen said that something is selected.
    static SELECTED: Cell<usize> = const { Cell::new(0) };
}

pub fn main() {
    // SAFETY: the first call that has to do with windows.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mt = main_thread();
    for (name, test) in TESTS {
        test(&Driver::open(mt, ALL_ON));
        println!("ok: {name}");
    }
    shortcuts_can_say_what_to_do(mt);
    println!("ok: shortcuts can say what to do");
    a_tool_that_is_off_can_not_be_used(mt);
    println!("ok: a tool that is off can not be used");
    a_color_can_be_picked(mt);
    the_screen_can_be_measured(mt);
    println!("ok: a color can be picked");
    the_last_area_can_be_taken_again(mt);
    println!("ok: the last area can be taken again");
    let options = Options {
        icon_buttons: true,
        ..ALL_ON
    };
    every_button_works(&Driver::open(mt, options));
    println!("ok: icon buttons work the same");
    closing_leaves_nothing(mt);
    println!("ok: closing leaves nothing");
    a_pinned_picture_listens(mt);
    println!("ok: a pinned picture listens");
    super::tools::check(env!("CARGO_BIN_EXE_boomrust"), 1, 0);
    if std::env::var_os("CI").is_some() {
        super::tools::recent_captures(env!("CARGO_BIN_EXE_boomrust"));
        super::tools::clipboard_history(
            env!("CARGO_BIN_EXE_boomrust"),
            |text| again(|| clipboard::copy_text(text)),
            |picture| again(|| clipboard::copy_picture(picture)),
            Some(&|text| {
                again(|| copy_secret(text));
                again(|| clipboard::copy_secret(text));
            }),
        );
        super::tools::change_text(
            env!("CARGO_BIN_EXE_boomrust"),
            |text| again(|| clipboard::copy_text(text)),
            text_now,
            Some(&|text| again(|| copy_secret(text))),
        );
        super::tools::port_finder(env!("CARGO_BIN_EXE_boomrust"), text_now);
        super::tools::draw_on_screen(env!("CARGO_BIN_EXE_boomrust"), |number| {
            window_owner() == number
        });
        snap_windows(mt);
        super::tools::saved_history(
            env!("CARGO_BIN_EXE_boomrust"),
            |text| again(|| clipboard::copy_text(text)),
            |picture| again(|| clipboard::copy_picture(picture)),
        );
    } else {
        println!("skipped: the clipboard history, because it needs the clipboard of the user");
    }
    super::tools::timer(env!("CARGO_BIN_EXE_boomrust"));
    super::tools::main_window(env!("CARGO_BIN_EXE_boomrust"), |_| {});
    let requests = || {
        let answer = std::process::Command::new("powercfg")
            .arg("/requests")
            .output();
        String::from_utf8_lossy(&answer.unwrap().stdout).into_owned()
    };
    // Only administrators may ask.
    if !requests().contains("SYSTEM:") {
        println!("skipped: this account may not see what keeps the computer awake");
        return;
    }
    super::tools::keep_awake(env!("CARGO_BIN_EXE_boomrust"), |_| {
        let answer = requests();
        let part = |from: &str, to: &str| {
            let rest = answer.split_once(from).map_or("", |(_, rest)| rest);
            let part = rest.split_once(to).map_or(rest, |(part, _)| part);
            part.contains(REASON)
        };
        (part("SYSTEM:", "AWAYMODE:"), part("DISPLAY:", "SYSTEM:"))
    });
}

/// Another program can have the clipboard open just then.
fn again(copy: impl Fn() -> Result<(), String>) {
    let mut done = copy();
    for _ in 0..20 {
        if done.is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
        done = copy();
    }
    done.unwrap();
}

/// Copies a text the way password managers do.
fn copy_secret(text: &str) -> Result<(), String> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let copy = |kind: u32| {
        // SAFETY: the memory is as long as the text, and belongs to the clipboard after that.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
            let to = GlobalLock(memory).cast::<u16>();
            std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
            // It says so with an error when nothing locks the memory any more.
            let _ = GlobalUnlock(memory);
            SetClipboardData(kind, Some(HANDLE(memory.0)))
        }
    };
    // SAFETY: plain values.
    let done = unsafe {
        OpenClipboard(None).map_err(|error| error.to_string())?;
        let mark = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let done = EmptyClipboard()
            .and_then(|()| copy(mark))
            .and_then(|_| copy(CF_UNICODETEXT.0.into()));
        let _ = CloseClipboard();
        done
    };
    done.map(|_| ()).map_err(|error| error.to_string())
}

type Test = fn(&Driver);

fn shortcuts_can_say_what_to_do(mt: MainThread) {
    for (then, outcome) in [
        (Then::Copy, Outcome::Copy(DRAGGED)),
        (Then::Save, Outcome::Save(DRAGGED)),
        (Then::Both, Outcome::CopyAndSave(DRAGGED)),
        (Then::Record, Outcome::Record(DRAGGED)),
        (Then::Text, Outcome::Text(DRAGGED)),
    ] {
        let screen = Driver::open(mt, Options { then, ..ALL_ON });
        screen.drag((100, 80), (599, 399));
        assert_eq!(OUTCOME.take(), Some(outcome));
        assert_eq!(SELECTED.get(), 0);
    }
}

/// Recording works without screenshots, and the other way around.
fn a_tool_that_is_off_can_not_be_used(mt: MainThread) {
    let (can_record, can_scroll) = (false, false);
    let options = Options {
        can_record,
        can_scroll,
        ..ALL_ON
    };
    let screen = Driver::open(mt, options);
    screen.drag((100, 80), (599, 399));
    assert_eq!(screen.key(b'R'.into(), &[CONTROL]), None);
    assert!(!screen.has_button("Record"));
    assert!(!screen.has_button("Scroll"));
    assert!(screen.has_button("Copy"));
    drop(screen);

    let then = Then::Record;
    let screen = Driver::open(mt, Options { then, ..ALL_ON });
    screen.send(WM_LBUTTONDOWN, 1, (100, 80));
    screen.send(WM_MOUSEMOVE, 1, (599, 399));
    for key in b"CSEP" {
        assert_eq!(screen.key((*key).into(), &[CONTROL]), None);
    }
    assert_eq!(screen.key(VK_RETURN.0, &[]), None);
    screen.send(WM_LBUTTONUP, 0, (599, 399));
    assert_eq!(OUTCOME.take(), Some(Outcome::Record(DRAGGED)));
    drop(screen);

    let then = Then::Text;
    let screen = Driver::open(mt, Options { then, ..ALL_ON });
    screen.send(WM_LBUTTONDOWN, 1, (100, 80));
    screen.send(WM_MOUSEMOVE, 1, (599, 399));
    for key in b"CSEPR" {
        assert_eq!(screen.key((*key).into(), &[CONTROL]), None);
    }
    screen.send(WM_LBUTTONUP, 0, (599, 399));
    assert_eq!(OUTCOME.take(), Some(Outcome::Text(DRAGGED)));
}

/// Nothing is selected. A click takes the color of one pixel.
fn a_color_can_be_picked(mt: MainThread) {
    let options = Options {
        then: Then::Color,
        magnifier: false,
        last: Some(DRAGGED),
        ..ALL_ON
    };
    // The pixel at (240, 240) of the made-up picture.
    let first = [34 + 40, 48 + 40, 120];
    let screen = Driver::open(mt, options);
    for key in b"RWM" {
        assert_eq!(screen.key((*key).into(), &[]), None);
    }
    for key in b"ACSR" {
        assert_eq!(screen.key((*key).into(), &[CONTROL]), None);
    }
    assert_eq!(SELECTED.get(), 0);
    // It takes what is under the pointer when the button goes up.
    screen.send(WM_LBUTTONDOWN, 1, (100, 80));
    screen.send(WM_MOUSEMOVE, 1, (240, 240));
    assert_eq!(OUTCOME.take(), None);
    screen.send(WM_LBUTTONUP, 0, (240, 240));
    assert_eq!(OUTCOME.take(), Some(Outcome::Color(first)));
    drop(screen);

    let screen = Driver::open(mt, options);
    screen.send(WM_MOUSEMOVE, 0, (240, 240));
    for _ in 0..2 {
        assert_eq!(screen.key(VK_RIGHT.0, &[]), None);
    }
    assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Color(first)));
    // Twice ten pixels further there is another square.
    for _ in 0..2 {
        assert_eq!(screen.key(VK_RIGHT.0, &[SHIFT]), None);
    }
    let color = Outcome::Color([37, 48, 120]);
    assert_eq!(screen.key(b'C'.into(), &[]), Some(color));
    assert_eq!(screen.key(VK_ESCAPE.0, &[]), Some(Outcome::Cancel));
}

/// A click measures the square under the pointer, and a drag what it covers.
fn the_screen_can_be_measured(mt: MainThread) {
    let options = Options {
        then: Then::Measure,
        magnifier: false,
        last: Some(DRAGGED),
        ..ALL_ON
    };
    let square = |x, y| PixelRect {
        x,
        y,
        width: 20,
        height: 20,
    };
    let screen = Driver::open(mt, options);
    for key in b"RWM" {
        assert_eq!(screen.key((*key).into(), &[]), None);
    }
    for key in b"ACSR" {
        assert_eq!(screen.key((*key).into(), &[CONTROL]), None);
    }
    screen.send(WM_LBUTTONDOWN, 1, (250, 250));
    assert_eq!(OUTCOME.take(), None);
    screen.send(WM_LBUTTONUP, 0, (250, 250));
    let measured = Some(Outcome::Measure(square(240, 240)));
    assert_eq!(OUTCOME.take(), measured);
    drop(screen);

    let screen = Driver::open(mt, options);
    screen.send(WM_MOUSEMOVE, 0, (250, 250));
    // Ten pixels further there is another square.
    assert_eq!(screen.key(VK_RIGHT.0, &[SHIFT]), None);
    let measured = Some(Outcome::Measure(square(260, 240)));
    assert_eq!(screen.key(ENTER, &[]), measured);
    drop(screen);

    let screen = Driver::open(mt, options);
    screen.drag((100, 80), (599, 399));
    assert_eq!(OUTCOME.take(), Some(Outcome::Measure(DRAGGED)));
    assert_eq!(SELECTED.get(), 0);
}

fn the_last_area_can_be_taken_again(mt: MainThread) {
    let last = Some(DRAGGED);
    let screen = Driver::open(mt, Options { last, ..ALL_ON });
    assert_eq!(screen.key(b'R'.into(), &[]), None);
    assert_eq!(SELECTED.get(), 1);
    assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(DRAGGED)));
}

fn closing_leaves_nothing(mt: MainThread) {
    let screen = Driver::open(mt, ALL_ON);
    let window = screen.window;
    // The picture does not fit any more.
    screen.send(WM_DISPLAYCHANGE, 0, (0, 0));
    assert_eq!(OUTCOME.take(), Some(Outcome::Cancel));
    drop(screen);
    // SAFETY: Windows checks the handle.
    assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
}

const ENTER: u16 = VK_RETURN.0;
const CONTROL: u16 = VK_CONTROL.0;
const SHIFT: u16 = VK_SHIFT.0;
const ALT: u16 = VK_MENU.0;

const TESTS: [(&str, Test); 16] = [
    (
        "W and M turn window highlights and the magnifier off and on",
        |screen| {
            for (key, switch) in [(b'W', Switch::HighlightWindows), (b'M', Switch::Magnifier)] {
                for on in [false, true] {
                    let switched = Some(Outcome::Switched(switch, on));
                    assert_eq!(screen.key(key.into(), &[]), switched);
                }
            }
            assert_eq!(SELECTED.get(), 0);
        },
    ),
    ("C copies the color under the pointer", |screen| {
        // The pixel at (240, 240) of the made-up picture.
        let color = Outcome::Color([34 + 40, 48 + 40, 120]);
        assert_eq!(screen.key(b'C'.into(), &[]), Some(color));
        assert_eq!(screen.key(b'R'.into(), &[]), None, "there is no last area");
        assert_eq!(SELECTED.get(), 0);
    }),
    ("Space moves the selection during a drag", |screen| {
        screen.send(WM_LBUTTONDOWN, 1, (100, 80));
        screen.send(WM_MOUSEMOVE, 1, (599, 399));
        screen.key(VK_SPACE.0, &[]);
        screen.send(WM_MOUSEMOVE, 1, (619, 439));
        screen.send(WM_KEYUP, VK_SPACE.0.into(), (0, 0));
        screen.send(WM_MOUSEMOVE, 1, (639, 439));
        screen.send(WM_LBUTTONUP, 0, (639, 439));
        let moved = PixelRect {
            x: 120,
            y: 120,
            width: 520,
            height: 320,
        };
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(moved)));
    }),
    ("a drag selects pixels and Enter copies them", |screen| {
        screen.drag((100, 80), (599, 399));
        assert_eq!(SELECTED.get(), 1);
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(DRAGGED)));
        // Also from the other corner.
        screen.drag((599, 399), (100, 80));
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(DRAGGED)));
    }),
    ("nothing happens without a selection", |screen| {
        assert_eq!(screen.key(ENTER, &[]), None);
        assert_eq!(screen.key(b'S'.into(), &[CONTROL]), None);
        assert_eq!(screen.key(VK_LEFT.0, &[]), None);
        assert!(screen.buttons_hidden());
        assert_eq!(SELECTED.get(), 0);
    }),
    ("Escape and Alt+F4 cancel", |screen| {
        assert_eq!(screen.key(VK_ESCAPE.0, &[]), Some(Outcome::Cancel));
        assert_eq!(screen.key(0x73, &[ALT]), Some(Outcome::Cancel));
    }),
    ("a right click cancels", |screen| {
        screen.send(WM_RBUTTONDOWN, 2, (20, 20));
        assert_eq!(OUTCOME.take(), Some(Outcome::Cancel));
    }),
    ("a click takes the front window", |screen| {
        screen.click((240, 240));
        assert_eq!(
            screen.key(b'C'.into(), &[CONTROL]),
            Some(Outcome::Copy(FRONT))
        );
    }),
    (
        "a window past the edge is cut, and the desktop means everything",
        |screen| {
            screen.click((1360, 800));
            let cut = PixelRect {
                x: 1000,
                y: 600,
                width: 400,
                height: 240,
            };
            let saved = screen.key(b'S'.into(), &[CONTROL]);
            assert_eq!(saved, Some(Outcome::Save(cut)));
            screen.click((10, 10));
            let edited = screen.key(b'E'.into(), &[CONTROL]);
            assert_eq!(edited, Some(Outcome::Edit(ALL)));
        },
    ),
    ("Ctrl+A selects everything without a mouse", |screen| {
        assert_eq!(screen.key(b'A'.into(), &[CONTROL]), None);
        assert!(!screen.buttons_hidden());
        assert_eq!(SELECTED.get(), 1);
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(ALL)));
    }),
    ("arrow keys move and resize", |screen| {
        screen.drag((100, 80), (599, 399));
        screen.key(VK_RIGHT.0, &[]);
        screen.key(VK_DOWN.0, &[SHIFT]);
        screen.key(VK_LEFT.0, &[ALT]);
        screen.key(VK_DOWN.0, &[SHIFT, ALT]);
        let expected = PixelRect {
            x: 101,
            y: 90,
            width: 499,
            height: 330,
        };
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(expected)));
    }),
    ("a tiny movement is still a click", |screen| {
        screen.drag((240, 240), (242, 242));
        assert_eq!(screen.key(ENTER, &[]), Some(Outcome::Copy(FRONT)));
    }),
    ("Ctrl+R records and Ctrl+P pins", |screen| {
        screen.drag((100, 80), (599, 399));
        let recorded = screen.key(b'R'.into(), &[CONTROL]);
        assert_eq!(recorded, Some(Outcome::Record(DRAGGED)));
        let pinned = screen.key(b'P'.into(), &[CONTROL]);
        assert_eq!(pinned, Some(Outcome::Pin(DRAGGED)));
    }),
    ("Alt takes a part of a window", |screen| {
        let part = |x, y, width, height| {
            Some(Outcome::Copy(PixelRect {
                x,
                y,
                width,
                height,
            }))
        };
        let taken = |at| {
            screen.click(at);
            screen.key(ENTER, &[])
        };
        let (sidebar, page) = ((1060, 700), (1300, 760));
        screen.key(ALT, &[ALT]);
        assert_eq!(taken(sidebar), part(1000, 600, 120, 240));
        // A pattern has no parts, so this takes the window.
        assert_eq!(taken((300, 300)), part(200, 200, 600, 400));
        assert_eq!(taken(page), part(1120, 680, 280, 160));
        screen.send(WM_SYSKEYUP, ALT.into(), (0, 0));
        assert_eq!(taken(page), part(1000, 600, 400, 240));
    }),
    ("the wheel makes a part larger", |screen| {
        screen.key(ALT, &[ALT]);
        screen.send(WM_MOUSEMOVE, 0, (1300, 760));
        // Far more than there are steps.
        screen.send(WM_MOUSEWHEEL, (120 * 50) << 16, (1300, 760));
        screen.click((1300, 760));
        let Some(Outcome::Copy(area)) = screen.key(ENTER, &[]) else {
            panic!("something is selected");
        };
        assert_eq!((area.x, area.y), (1000, 600), "the whole window");
        screen.send(WM_SYSKEYUP, ALT.into(), (0, 0));
    }),
    ("every button works and has a name", every_button_works),
];

/// Moves a plain window of this test, which answers like that of another program.
fn snap_windows(_: MainThread) {
    let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
    // SAFETY: this class is part of Windows, and the texts never change.
    let window = unsafe {
        let (class, title) = (w!("STATIC"), w!("Snap me"));
        let kind = WINDOW_EX_STYLE::default();
        CreateWindowExW(
            kind, class, title, style, 200, 150, 500, 300, None, None, None, None,
        )
    }
    .unwrap();
    let answer = || {
        let mut message = MSG::default();
        // SAFETY: Windows fills one message, and gets the same one back.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stay_in_front = || {
        answer();
        let start = Instant::now();
        loop {
            // SAFETY: plain values.
            let front = unsafe { GetForegroundWindow() };
            if front == window {
                break;
            }
            // The computers of GitHub can start with the search of Windows open. It lets nothing in front of it,
            // `Esc` does not close it, and it can come back. This test runs only there, so it may end that program.
            if text(front) == "Search" {
                let end = std::process::Command::new("taskkill")
                    .args(["/f", "/im", "SearchHost.exe"])
                    .output();
                println!("ended the search of Windows: {end:?}");
                std::thread::sleep(Duration::from_secs(1));
            }
            // Not the first window of this test that Windows finds, which can be another one.
            dialog::come_forward(window);
            answer();
            let is_late = start.elapsed().as_secs() >= 20;
            assert!(!is_late, "\"{}\" stays in front", text(front));
        }
    };
    stay_in_front();
    let free = capture::displays()[0].free;
    let frame = || front_window::seen(window).unwrap();
    super::tools::snap_windows(env!("CARGO_BIN_EXE_boomrust"), free, frame, stay_in_front);
    // SAFETY: the window belongs to this thread.
    unsafe { DestroyWindow(window) }.unwrap();
}

fn a_pinned_picture_listens(mt: MainThread) {
    thread_local! {
        static WISH: Cell<Option<(u32, Wish)>> = const { Cell::new(None) };
    }
    let rgba: Vec<u8> = (0..300 * 200u32)
        .flat_map(|n| [(n % 300) as u8, (n / 300) as u8, 90, 255])
        .collect();
    let picture = Picture::new(300, 200, rgba).unwrap();
    let place = PointRect {
        x: 80.0,
        y: 90.0,
        width: 300.0,
        height: 200.0,
    };
    let pin = Pin::new(mt, 7, picture.clone(), place, |number, wish| {
        WISH.set(Some((number, wish)));
    })
    .unwrap();
    assert_eq!(pin.picture(), Ok(picture));
    assert_eq!(pin.frame(), place);
    let window = pin.window();
    assert_eq!(text(window), "Pinned picture");
    // SAFETY: the window is valid.
    assert!(unsafe { IsWindowVisible(window) }.as_bool());
    let key = |key: u16, held: &[u16]| {
        send_key(window, key, held);
        WISH.take().map(|(_, wish)| wish)
    };
    assert_eq!(key(b'C'.into(), &[CONTROL]), Some(Wish::Copy));
    assert_eq!(key(b'S'.into(), &[CONTROL]), Some(Wish::Save));
    assert_eq!(key(b'E'.into(), &[CONTROL]), Some(Wish::Edit));
    assert_eq!(key(b'W'.into(), &[CONTROL]), Some(Wish::Close));
    assert_eq!(key(VK_ESCAPE.0, &[]), Some(Wish::Close));
    assert_eq!(key(b'C'.into(), &[]), None);
    // The button in the top right corner.
    send(window, WM_LBUTTONDOWN, 1, (280, 20));
    assert_eq!(WISH.take(), Some((7, Wish::Close)));
    send(window, WM_CLOSE, 0, (0, 0));
    assert_eq!(WISH.take(), Some((7, Wish::Close)), "Alt+F4");
    // The wheel makes it larger, around the pointer.
    send(window, WM_MOUSEWHEEL, 240 << 16, (80, 90));
    let larger = pin.frame();
    assert!(larger.width > 350.0, "{larger:?}");
    assert_eq!((larger.x, larger.y), (80.0, 90.0));
    look(window);
    drop(pin);
    // SAFETY: Windows checks the handle.
    assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
}

fn every_button_works(screen: &Driver) {
    screen.drag((100, 80), (599, 399));
    assert!(!screen.buttons_hidden());
    for (name, outcome) in [
        ("Copy", Outcome::Copy(DRAGGED)),
        ("Save", Outcome::Save(DRAGGED)),
        ("Edit", Outcome::Edit(DRAGGED)),
        ("Pin", Outcome::Pin(DRAGGED)),
        ("Scroll", Outcome::Scroll(DRAGGED)),
        ("Record", Outcome::Record(DRAGGED)),
        ("Cancel", Outcome::Cancel),
    ] {
        // Tab reaches them in this order, and Enter presses them.
        screen.key(VK_TAB.0, &[]);
        let button = screen.button(name);
        // SAFETY: plain questions about valid windows.
        let (focus, area) = unsafe {
            let mut area = RECT::default();
            GetClientRect(button, &mut area).unwrap();
            (GetFocus(), area)
        };
        assert_eq!(focus, button, "{name}");
        send_key(button, ENTER, &[]);
        assert_eq!(OUTCOME.take(), Some(outcome));
        let middle = (area.right / 2, area.bottom / 2);
        send(button, WM_LBUTTONDOWN, 1, middle);
        send(button, WM_LBUTTONUP, 0, middle);
        assert_eq!(OUTCOME.take(), Some(outcome));
        // Letting go next to the button does nothing.
        send(button, WM_LBUTTONDOWN, 1, middle);
        send(button, WM_MOUSEMOVE, 1, (middle.0, middle.1 + 120));
        send(button, WM_LBUTTONUP, 0, (middle.0, middle.1 + 120));
        assert_eq!(OUTCOME.take(), None);
        // What a screen reader does.
        send(button, BM_CLICK, 0, (0, 0));
        assert_eq!(OUTCOME.take(), Some(outcome));
        // Shortcuts work from here too.
        send_key(button, b'C'.into(), &[CONTROL]);
        assert_eq!(OUTCOME.take(), Some(Outcome::Copy(DRAGGED)));
    }
}

const ALL_ON: Options = Options {
    highlight_windows: true,
    magnifier: true,
    icon_buttons: false,
    can_record: true,
    can_scroll: true,
    then: Then::Choose,
    colors: ColorFormat::Hex,
    ruler_scale: 1.0,
    last: None,
};
const DRAGGED: PixelRect = PixelRect {
    x: 100,
    y: 80,
    width: 500,
    height: 320,
};
const FRONT: PixelRect = PixelRect {
    x: 200,
    y: 200,
    width: 600,
    height: 400,
};
const ALL: PixelRect = PixelRect {
    x: 0,
    y: 0,
    width: SIZE.0 as u32,
    height: SIZE.1 as u32,
};

struct Driver {
    _screen: CaptureScreen,
    window: HWND,
}

impl Driver {
    fn open(mt: MainThread, options: Options) -> Self {
        OUTCOME.set(None);
        SELECTED.set(0);
        let screen = CaptureScreen::open(mt, shot(), options, |_, outcome| match outcome {
            Outcome::Selected => SELECTED.set(SELECTED.get() + 1),
            outcome => OUTCOME.set(Some(outcome)),
        })
        .unwrap();
        let driver = Self {
            window: screen.window(),
            _screen: screen,
        };
        // SAFETY: the window is valid.
        assert!(unsafe { IsWindowVisible(driver.window) }.as_bool());
        driver.send(WM_MOUSEMOVE, 0, (240, 240));
        look(driver.window);
        driver
    }

    fn send(&self, message: u32, what: usize, at: (i32, i32)) {
        send(self.window, message, what, at);
    }

    fn drag(&self, from: (i32, i32), to: (i32, i32)) {
        self.send(WM_LBUTTONDOWN, 1, from);
        self.send(
            WM_MOUSEMOVE,
            1,
            (i32::midpoint(from.0, to.0), i32::midpoint(from.1, to.1)),
        );
        self.send(WM_MOUSEMOVE, 1, to);
        look(self.window);
        self.send(WM_LBUTTONUP, 0, to);
        look(self.window);
    }

    fn click(&self, at: (i32, i32)) {
        self.send(WM_LBUTTONDOWN, 1, at);
        self.send(WM_LBUTTONUP, 0, at);
        look(self.window);
    }

    fn key(&self, key: u16, held: &[u16]) -> Option<Outcome> {
        send_key(self.window, key, held);
        OUTCOME.take()
    }

    fn has_button(&self, name: &str) -> bool {
        let (class, name) = (HSTRING::from("BUTTON"), HSTRING::from(name));
        // SAFETY: the window is valid.
        unsafe { FindWindowExW(Some(self.window), None, &class, &name) }.is_ok()
    }

    fn button(&self, name: &str) -> HWND {
        // SAFETY: the window is valid.
        let button = unsafe {
            FindWindowExW(
                Some(self.window),
                None,
                &HSTRING::from("BUTTON"),
                &HSTRING::from(name),
            )
        };
        let button = button.expect(name);
        let mut class = [0; 16];
        // SAFETY: Windows gets the length of the memory. Screen readers go by this class.
        let length = unsafe { GetClassNameW(button, &mut class) } as usize;
        assert_eq!(String::from_utf16_lossy(&class[..length]), "Button");
        button
    }

    fn buttons_hidden(&self) -> bool {
        // SAFETY: the button is valid.
        !unsafe { IsWindowVisible(self.button("Copy")) }.as_bool()
    }
}

fn text(window: HWND) -> String {
    let mut text = [0; 200];
    // SAFETY: Windows gets the length of the memory.
    let length = unsafe { GetWindowTextW(window, &mut text) } as usize;
    String::from_utf16_lossy(&text[..length])
}

/// The wheel gives places on the screen, all others places in the window.
fn send(window: HWND, message: u32, what: usize, (x, y): (i32, i32)) {
    let mut at = [POINT { x, y }];
    // SAFETY: the window is valid, and Windows changes one point.
    unsafe {
        if message == WM_MOUSEWHEEL && text(window) != "Pinned picture" {
            MapWindowPoints(Some(window), None, &mut at);
        }
        let place = (at[0].x & 0xffff) | (at[0].y << 16);
        let place = LPARAM(place as isize);
        SendMessageW(window, message, Some(WPARAM(what)), Some(place));
    }
}

/// Only this program believes that the `held` keys are down.
fn send_key(window: HWND, key: u16, held: &[u16]) {
    let hold = |held: &[u16]| {
        let mut keys = [0; 256];
        for key in held {
            keys[usize::from(*key)] = 0x80;
        }
        // SAFETY: the state of all 256 keys.
        unsafe { SetKeyboardState(&keys) }.unwrap();
    };
    hold(held);
    let message = if held.contains(&ALT) {
        WM_SYSKEYDOWN
    } else {
        WM_KEYDOWN
    };
    send(window, message, key.into(), (0, 0));
    hold(&[]);
}

/// Lets the window paint and answer.
fn look(window: HWND) {
    let seconds = std::env::var("BOOMRUST_LOOK")
        .ok()
        .and_then(|seconds| seconds.parse().ok());
    if seconds.is_some() {
        println!("window {}", window.0 as usize);
    }
    let until = Instant::now() + seconds.map_or(Duration::ZERO, Duration::from_secs_f64);
    loop {
        let mut message = MSG::default();
        // SAFETY: the usual loop of a program with windows. The real mouse has no say here.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if (WM_MOUSEMOVE..=WM_MOUSEWHEEL).contains(&message.message) {
                    continue;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn shot() -> Shot {
    let (width, height) = SIZE;
    let pixels = (0..width * height)
        .flat_map(|n| {
            let (x, y) = (n % width, n / width);
            // The second window has a sidebar and a toolbar.
            if x >= 1000 && y >= 600 {
                let gray = match (x, y) {
                    (0..1120, _) => 200,
                    (_, 0..680) => 230,
                    _ => 255,
                };
                return [gray, gray, gray, 255];
            }
            let light = if (x / 20 + y / 20) % 2 == 0 { 40 } else { 0 };
            [(x / 7) as u8 + light, (y / 5) as u8 + light, 120, 255]
        })
        .collect();
    let picture = Picture::new(width as u32, height as u32, pixels).unwrap();
    let rect = |x, y, width, height| PointRect {
        x,
        y,
        width,
        height,
    };
    let area = rect(120.0, 120.0, width.into(), height.into());
    let display = Display {
        monitor: Default::default(),
        area,
        free: area,
        scale: 2.0,
    };
    let windows = vec![
        rect(200.0, 200.0, 600.0, 400.0),
        rect(1000.0, 600.0, 800.0, 800.0),
    ];
    Shot::new(display, Canvas::of(&picture).unwrap(), windows)
}
