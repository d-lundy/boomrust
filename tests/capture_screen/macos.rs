//! Opens the real capture screen in a small window, on a made-up picture, and drives it
//! with mouse and key events. Needs a desktop session but no permission.
//!
//! `BOOMRUST_LOOK=<seconds>` keeps it open after each step, to look at it.

use std::{cell::Cell, time::Duration};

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
        awake::REASON,
        capture::Shot,
        capture_screen::{CaptureScreen, Options, Outcome},
        clipboard, front_window,
        permission::{self, Permission},
        pin::{Pin, Wish},
    },
};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent,
    NSEventMask, NSEventModifierFlags, NSEventType, NSPasteboard, NSScreen, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGImageAlphaInfo,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGColorSpaceSRGB, kCGWindowOwnerPID,
};
use objc2_foundation::{
    NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSSize, NSString,
};

const SIZE: (f64, f64) = (700.0, 420.0);
const SCALE: f64 = 2.0;

thread_local! {
    static OUTCOME: Cell<Option<Outcome>> = const { Cell::new(None) };
    /// How often the capture screen said that something is selected.
    static SELECTED: Cell<usize> = const { Cell::new(0) };
}

pub fn main() {
    let mtm = MainThreadMarker::new().expect("tests with their own main use the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    for (name, test) in TESTS {
        test(&Driver::open(mtm, ALL_ON));
        println!("ok: {name}");
    }
    shortcuts_can_say_what_to_do(mtm);
    println!("ok: shortcuts can say what to do");
    a_tool_that_is_off_can_not_be_used(mtm);
    println!("ok: a tool that is off can not be used");
    a_color_can_be_picked(mtm);
    the_screen_can_be_measured(mtm);
    println!("ok: a color can be picked");
    the_last_area_can_be_taken_again(mtm);
    println!("ok: the last area can be taken again");
    icon_buttons_work_the_same(mtm);
    println!("ok: icon buttons work the same");
    a_pinned_picture_listens(mtm);
    println!("ok: a pinned picture listens");
    // The keys, and the displays if boomrust may see them.
    let listeners = 1 + usize::from(permission::granted());
    super::tools::check(env!("CARGO_BIN_EXE_boomrust"), 1, listeners);
    // Not the clipboard of the user.
    let board = NSPasteboard::pasteboardWithUniqueName();
    // SAFETY: only this thread uses the environment.
    unsafe { std::env::set_var("BOOMRUST_CLIPBOARD", board.name().to_string()) };
    let copy_secret = |text: &str| {
        board.clearContents();
        let text = NSString::from_str(text);
        for kind in ["org.nspasteboard.ConcealedType", "public.utf8-plain-text"] {
            assert!(board.setString_forType(&text, &NSString::from_str(kind)));
        }
    };
    super::tools::clipboard_history(
        env!("CARGO_BIN_EXE_boomrust"),
        |text| clipboard::copy_text(text).unwrap(),
        |picture| clipboard::copy_picture(picture).unwrap(),
        Some(&copy_secret),
    );
    super::tools::change_text(
        env!("CARGO_BIN_EXE_boomrust"),
        |text| clipboard::copy_text(text).unwrap(),
        text_now,
        Some(&copy_secret),
    );
    super::tools::port_finder(env!("CARGO_BIN_EXE_boomrust"), text_now);
    // It would cover the screen of a user.
    if std::env::var_os("CI").is_some() {
        super::tools::draw_on_screen(env!("CARGO_BIN_EXE_boomrust"), |number| {
            window_owner(mtm) == Some(number)
        });
        snap_windows(mtm);
    }
    super::tools::saved_history(
        env!("CARGO_BIN_EXE_boomrust"),
        |text| clipboard::copy_text(text).unwrap(),
        |picture| clipboard::copy_picture(picture).unwrap(),
    );
    board.clearContents();
    super::tools::timer(env!("CARGO_BIN_EXE_boomrust"));
    super::tools::main_window(env!("CARGO_BIN_EXE_boomrust"), |_| {});
    super::tools::keep_awake(env!("CARGO_BIN_EXE_boomrust"), |number| {
        let answer = std::process::Command::new("pmset")
            .args(["-g", "assertions"])
            .output()
            .unwrap();
        let answer = String::from_utf8_lossy(&answer.stdout).into_owned();
        let process = format!("pid {number}(");
        let has = |kind: &str| {
            let mut lines = answer.lines().filter(|line| line.contains(&process));
            lines.any(|line| line.contains(kind) && line.contains(REASON))
        };
        (
            has("PreventUserIdleSystemSleep"),
            has("PreventUserIdleDisplaySleep"),
        )
    });
}

/// Moves a plain window of this test, which answers like that of another program.
fn snap_windows(mtm: MainThreadMarker) {
    if front_window::permission() != Permission::Granted {
        return println!("skipped: moving windows, because macOS does not allow it here");
    }
    let frame = NSRect::new(NSPoint::new(200.0, 200.0), NSSize::new(500.0, 300.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable;
    // SAFETY: the window is not released when it closes, because `window` still owns it.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    let app = NSApplication::sharedApplication(mtm);
    let answer = || {
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        // SAFETY: the name never changes.
        let mode = unsafe { NSDefaultRunLoopMode };
        let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&soon),
            mode,
            true,
        );
        if let Some(event) = event {
            app.sendEvent(&event);
        }
    };
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    window.makeKeyAndOrderFront(None);
    let start = std::time::Instant::now();
    while !app.isActive() || !window.isKeyWindow() {
        #[expect(
            deprecated,
            reason = "the new way only works if the other program agrees"
        )]
        app.activateIgnoringOtherApps(true);
        answer();
        assert!(
            start.elapsed().as_secs() < 20,
            "the window does not get to the front"
        );
    }
    let screen = NSScreen::screens(mtm).firstObject().unwrap();
    let from_top = |frame: NSRect| PointRect {
        x: frame.origin.x,
        y: screen.frame().size.height - frame.origin.y - frame.size.height,
        width: frame.size.width,
        height: frame.size.height,
    };
    let free = from_top(screen.visibleFrame());
    let now = || from_top(window.frame());
    super::tools::snap_windows(env!("CARGO_BIN_EXE_boomrust"), free, now, answer);
    window.close();
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

/// The process that gets a click in the middle of the screen.
fn window_owner(mtm: MainThreadMarker) -> Option<u32> {
    let screen = NSScreen::mainScreen(mtm)?.frame().size;
    let middle = NSPoint::new(screen.width / 2.0, screen.height / 2.0);
    let window = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(middle, 0, mtm);
    let list = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionIncludingWindow,
        window.try_into().ok()?,
    )?;
    // SAFETY: it is a list of dictionaries that have texts as keys.
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    // SAFETY: the name of a key, which never changes.
    let owner = list.get(0)?.get(unsafe { kCGWindowOwnerPID })?;
    let owner = owner.downcast_ref::<CFNumber>()?.as_i64()?;
    owner.try_into().ok()
}

fn text_now() -> Option<String> {
    match clipboard::copied() {
        Clip::Text(text, _) => Some(text),
        _ => None,
    }
}

type Test = fn(&Driver);

fn shortcuts_can_say_what_to_do(mtm: MainThreadMarker) {
    for (then, outcome) in [
        (Then::Copy, Outcome::Copy(DRAGGED)),
        (Then::Save, Outcome::Save(DRAGGED)),
        (Then::Both, Outcome::CopyAndSave(DRAGGED)),
        (Then::Record, Outcome::Record(DRAGGED)),
        (Then::Text, Outcome::Text(DRAGGED)),
    ] {
        let screen = Driver::open(mtm, Options { then, ..ALL_ON });
        screen.drag((50.0, 40.0), (300.0, 200.0));
        assert_eq!(OUTCOME.take(), Some(outcome));
        assert_eq!(SELECTED.get(), 0);
    }
}

/// Recording works without screenshots, and the other way around.
fn a_tool_that_is_off_can_not_be_used(mtm: MainThreadMarker) {
    const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
    const COPIES: [(u16, &str); 4] = [(8, "c"), (1, "s"), (14, "e"), (35, "p")];
    let (can_record, can_scroll) = (false, false);
    let screen = Driver::open(
        mtm,
        Options {
            can_record,
            can_scroll,
            ..ALL_ON
        },
    );
    screen.drag((50.0, 40.0), (300.0, 200.0));
    assert_eq!(screen.key(15, "r", COMMAND), None);
    assert_eq!(screen.buttons(), ["Copy", "Save", "Edit", "Pin", "Cancel"]);
    drop(screen);

    let then = Then::Record;
    let screen = Driver::open(mtm, Options { then, ..ALL_ON });
    screen.mouse(NSEventType::LeftMouseDown, (50.0, 40.0));
    screen.mouse(NSEventType::LeftMouseDragged, (300.0, 200.0));
    for (code, key) in COPIES {
        assert_eq!(screen.key(code, key, COMMAND), None, "{key}");
    }
    assert_eq!(screen.key(36, "\r", NONE), None);
    screen.mouse(NSEventType::LeftMouseUp, (300.0, 200.0));
    assert_eq!(OUTCOME.take(), Some(Outcome::Record(DRAGGED)));
    drop(screen);

    let then = Then::Text;
    let screen = Driver::open(mtm, Options { then, ..ALL_ON });
    screen.mouse(NSEventType::LeftMouseDown, (50.0, 40.0));
    screen.mouse(NSEventType::LeftMouseDragged, (300.0, 200.0));
    for (code, key) in COPIES.into_iter().chain([(15, "r")]) {
        assert_eq!(screen.key(code, key, COMMAND), None, "{key}");
    }
    screen.mouse(NSEventType::LeftMouseUp, (300.0, 200.0));
    assert_eq!(OUTCOME.take(), Some(Outcome::Text(DRAGGED)));
}

/// Nothing is selected. A click takes the color of one pixel.
fn a_color_can_be_picked(mtm: MainThreadMarker) {
    const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
    let options = Options {
        then: Then::Color,
        magnifier: false,
        last: Some(DRAGGED),
        ..ALL_ON
    };
    // The pixels at (240, 240) and (242, 240) of the made-up picture.
    let (first, other) = ([34 + 40, 48 + 40, 120], [34 + 40, 40 + 48, 120]);
    let screen = Driver::open(mtm, options);
    for (code, key) in [(15, "r"), (13, "w"), (46, "m")] {
        assert_eq!(screen.key(code, key, NONE), None, "{key}");
    }
    for (code, key) in [(0, "a"), (8, "c"), (1, "s"), (15, "r")] {
        assert_eq!(screen.key(code, key, COMMAND), None, "{key}");
    }
    assert_eq!(SELECTED.get(), 0);
    // It takes what is under the pointer when the button goes up.
    screen.mouse(NSEventType::LeftMouseDown, (50.0, 40.0));
    screen.mouse(NSEventType::LeftMouseDragged, (120.0, 120.0));
    assert_eq!(OUTCOME.take(), None);
    screen.mouse(NSEventType::LeftMouseUp, (120.0, 120.0));
    assert_eq!(OUTCOME.take(), Some(Outcome::Color(first)));
    drop(screen);

    let screen = Driver::open(mtm, options);
    screen.mouse(NSEventType::MouseMoved, (120.0, 120.0));
    for _ in 0..2 {
        assert_eq!(screen.key(124, "", NONE), None);
    }
    assert_eq!(screen.key(36, "\r", NONE), Some(Outcome::Color(other)));
    // Ten pixels further there is another square.
    const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;
    for _ in 0..2 {
        assert_eq!(screen.key(124, "", SHIFT), None);
    }
    assert_eq!(
        screen.key(8, "c", NONE),
        Some(Outcome::Color([37, 48, 120]))
    );
    assert_eq!(screen.key(53, "\u{1b}", NONE), Some(Outcome::Cancel));
}

/// A click measures the square under the pointer, and a drag what it covers.
fn the_screen_can_be_measured(mtm: MainThreadMarker) {
    const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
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
    let screen = Driver::open(mtm, options);
    for (code, key) in [(15, "r"), (13, "w"), (46, "m")] {
        assert_eq!(screen.key(code, key, NONE), None, "{key}");
    }
    for (code, key) in [(0, "a"), (8, "c"), (1, "s"), (15, "r")] {
        assert_eq!(screen.key(code, key, COMMAND), None, "{key}");
    }
    screen.mouse(NSEventType::LeftMouseDown, (125.0, 125.0));
    assert_eq!(OUTCOME.take(), None);
    screen.mouse(NSEventType::LeftMouseUp, (125.0, 125.0));
    let measured = Some(Outcome::Measure(square(240, 240)));
    assert_eq!(OUTCOME.take(), measured);
    drop(screen);

    let screen = Driver::open(mtm, options);
    screen.mouse(NSEventType::MouseMoved, (125.0, 125.0));
    // Ten pixels further there is another square.
    const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;
    assert_eq!(screen.key(124, "", SHIFT), None);
    let measured = Some(Outcome::Measure(square(260, 240)));
    assert_eq!(screen.key(36, "\r", NONE), measured);
    drop(screen);

    let screen = Driver::open(mtm, options);
    screen.drag((50.0, 40.0), (300.0, 200.0));
    assert_eq!(OUTCOME.take(), Some(Outcome::Measure(DRAGGED)));
    assert_eq!(SELECTED.get(), 0);
}

fn the_last_area_can_be_taken_again(mtm: MainThreadMarker) {
    let last = Some(DRAGGED);
    let screen = Driver::open(mtm, Options { last, ..ALL_ON });
    assert_eq!(screen.key(15, "r", NONE), None);
    assert_eq!(SELECTED.get(), 1);
    assert_eq!(screen.key(36, "\r", NONE), Some(Outcome::Copy(DRAGGED)));
}

const TESTS: [(&str, Test); 16] = [
    (
        "W and M turn window highlights and the magnifier off and on",
        |screen| {
            for (code, key, switch) in [
                (13, "w", Switch::HighlightWindows),
                (46, "m", Switch::Magnifier),
            ] {
                for on in [false, true] {
                    let switched = Some(Outcome::Switched(switch, on));
                    assert_eq!(screen.key(code, key, NONE), switched);
                }
            }
            assert_eq!(SELECTED.get(), 0);
        },
    ),
    ("C copies the color under the pointer", |screen| {
        // The pixel at (240, 240) of the made-up picture.
        let color = Outcome::Color([34 + 40, 48 + 40, 120]);
        assert_eq!(screen.key(8, "c", NONE), Some(color));
        assert_eq!(screen.key(15, "r", NONE), None, "there is no last area");
        assert_eq!(SELECTED.get(), 0);
    }),
    ("Space moves the selection during a drag", |screen| {
        screen.mouse(NSEventType::LeftMouseDown, (50.0, 40.0));
        screen.mouse(NSEventType::LeftMouseDragged, (300.0, 200.0));
        screen.key(49, " ", NONE);
        screen.mouse(NSEventType::LeftMouseDragged, (310.0, 220.0));
        screen.key_up(49, " ");
        screen.mouse(NSEventType::LeftMouseDragged, (320.0, 220.0));
        screen.mouse(NSEventType::LeftMouseUp, (320.0, 220.0));
        let moved = PixelRect {
            x: 120,
            y: 120,
            width: 520,
            height: 320,
        };
        assert_eq!(screen.key(36, "\r", NONE), Some(Outcome::Copy(moved)));
    }),
    ("a drag selects pixels and Return copies them", |screen| {
        screen.drag((50.0, 40.0), (300.0, 200.0));
        assert_eq!(SELECTED.get(), 1);
        assert_eq!(screen.key(36, "\r", NONE), Some(Outcome::Copy(DRAGGED)));
    }),
    ("the shortcut's keys may still be held", |screen| {
        // macOS makes a right click, which cancels, out of a click with Control.
        let held = NSEventModifierFlags::Control | NSEventModifierFlags::Shift;
        screen.mouse_with(NSEventType::LeftMouseDown, (50.0, 40.0), held);
        screen.mouse_with(NSEventType::LeftMouseDragged, (300.0, 200.0), held);
        screen.mouse_with(NSEventType::LeftMouseUp, (300.0, 200.0), held);
        assert_eq!(OUTCOME.take(), None);
        assert_eq!(SELECTED.get(), 1);
        assert_eq!(screen.key(36, "\r", NONE), Some(Outcome::Copy(DRAGGED)));
    }),
    ("nothing happens without a selection", |screen| {
        assert_eq!(screen.key(36, "\r", NONE), None);
        assert_eq!(screen.key(1, "s", NSEventModifierFlags::Command), None);
        assert_eq!(screen.key(123, "", NONE), None);
        assert!(screen.buttons_hidden());
        assert_eq!(SELECTED.get(), 0);
    }),
    ("Escape cancels", |screen| {
        assert_eq!(screen.key(53, "\u{1b}", NONE), Some(Outcome::Cancel));
    }),
    ("a right click cancels", |screen| {
        screen.mouse(NSEventType::RightMouseDown, (10.0, 10.0));
        assert_eq!(OUTCOME.take(), Some(Outcome::Cancel));
    }),
    ("a click takes the front window", |screen| {
        screen.click((120.0, 120.0));
        let window = PixelRect {
            x: 200,
            y: 200,
            width: 600,
            height: 400,
        };
        assert_eq!(
            screen.key(8, "c", NSEventModifierFlags::Command),
            Some(Outcome::Copy(window))
        );
    }),
    (
        "a window past the edge is cut, and the desktop means everything",
        |screen| {
            screen.click((680.0, 400.0));
            let cut = PixelRect {
                x: 1000,
                y: 600,
                width: 400,
                height: 240,
            };
            assert_eq!(
                screen.key(1, "s", NSEventModifierFlags::Command),
                Some(Outcome::Save(cut))
            );
            screen.click((5.0, 5.0));
            let all = PixelRect::whole((1400, 840));
            assert_eq!(
                screen.key(14, "e", NSEventModifierFlags::Command),
                Some(Outcome::Edit(all))
            );
        },
    ),
    ("Command-A selects everything without a mouse", |screen| {
        assert_eq!(screen.key(0, "a", NSEventModifierFlags::Command), None);
        assert!(!screen.buttons_hidden());
        assert_eq!(SELECTED.get(), 1);
        assert_eq!(
            screen.key(36, "\r", NONE),
            Some(Outcome::Copy(PixelRect::whole((1400, 840))))
        );
    }),
    ("arrow keys move and resize", |screen| {
        screen.drag((50.0, 40.0), (300.0, 200.0));
        let shift = NSEventModifierFlags::Shift;
        let option = NSEventModifierFlags::Option;
        screen.key(124, "", NONE);
        screen.key(125, "", shift);
        screen.key(123, "", option);
        screen.key(125, "", shift | option);
        let expected = PixelRect {
            x: 101,
            y: 90,
            width: 499,
            height: 330,
        };
        assert_eq!(screen.key(76, "\u{3}", NONE), Some(Outcome::Copy(expected)));
    }),
    ("a tiny movement is still a click", |screen| {
        screen.drag((120.0, 120.0), (121.0, 121.0));
        let Some(Outcome::Copy(area)) = screen.key(36, "\r", NONE) else {
            panic!("the window under the pointer is selected");
        };
        assert_eq!(area.width, 600);
    }),
    ("Command-R records", |screen| {
        screen.drag((50.0, 40.0), (300.0, 200.0));
        assert_eq!(
            screen.key(15, "r", NSEventModifierFlags::Command),
            Some(Outcome::Record(DRAGGED))
        );
    }),
    ("option takes a part of a window", |screen| {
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
            screen.key(36, "\r", NONE)
        };
        let (sidebar, page) = ((530.0, 350.0), (650.0, 380.0));
        screen.option(true);
        assert_eq!(taken(sidebar), part(1000, 600, 120, 240));
        // A pattern has no parts, so this takes the window.
        assert_eq!(taken((150.0, 150.0)), part(200, 200, 600, 400));
        assert_eq!(taken(page), part(1120, 680, 280, 160));
        screen.option(false);
        assert_eq!(taken(page), part(1000, 600, 400, 240));
    }),
    ("every button works and has a name", every_button_works),
];

fn a_pinned_picture_listens(mtm: MainThreadMarker) {
    thread_local! {
        static WISH: Cell<Option<(u32, Wish)>> = const { Cell::new(None) };
    }
    let rgba: Vec<u8> = (0..300 * 200u32)
        .flat_map(|n| [(n % 300) as u8, (n / 300) as u8, 90, 255])
        .collect();
    let picture = Picture::new(300, 200, rgba).unwrap();
    let place = NSRect::new(NSPoint::new(80.0, 90.0), NSSize::new(150.0, 100.0));
    let pin = Pin::new(mtm, 7, picture.clone(), place, |number, wish| {
        WISH.set(Some((number, wish)));
    })
    .unwrap();
    assert_eq!(pin.picture(), Ok(picture));
    assert_eq!(pin.frame(), place);
    let windows = NSApplication::sharedApplication(mtm).windows();
    let window = windows
        .iter()
        .find(|window| window.title().to_string() == "Pinned picture")
        .expect("the pin is there");
    assert!(window.isVisible() && !window.isKeyWindow());
    window.makeKeyWindow();
    let key = |code, text: &str, held| {
        send_key(&window, NSEventType::KeyDown, code, text, held);
        WISH.take().map(|(_, wish)| wish)
    };
    const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
    assert_eq!(key(8, "c", COMMAND), Some(Wish::Copy));
    assert_eq!(key(1, "s", COMMAND), Some(Wish::Save));
    assert_eq!(key(14, "e", COMMAND), Some(Wish::Edit));
    assert_eq!(key(13, "w", COMMAND), Some(Wish::Close));
    assert_eq!(key(53, "\u{1b}", NONE), Some(Wish::Close));
    assert_eq!(key(8, "c", NONE), None);

    let view = window.contentView().unwrap();
    let close = view.subviews().firstObject().unwrap();
    assert_eq!(close.accessibilityLabel().unwrap().to_string(), "Close");
    assert!(close.accessibilityPerformPress());
    assert_eq!(WISH.take(), Some((7, Wish::Close)));

    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::RightMouseDown, NSPoint::new(60.0, 40.0), NONE, 0.0, window.windowNumber(), None, 0, 1, 1.0,
    )
    .unwrap();
    let menu = view.menuForEvent(&event).unwrap();
    assert_eq!(menu.numberOfItems(), 7);
    menu.performActionForItemAtIndex(1);
    assert_eq!(WISH.take(), Some((7, Wish::Copy)));
    drop(pin);
    assert!(!window.isVisible());
}

fn icon_buttons_work_the_same(mtm: MainThreadMarker) {
    let options = Options {
        icon_buttons: true,
        ..ALL_ON
    };
    every_button_works(&Driver::open(mtm, options));
}

fn every_button_works(screen: &Driver) {
    screen.drag((50.0, 40.0), (300.0, 200.0));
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
        let button = screen.button(name);
        assert_eq!(button.accessibilityRole().unwrap().to_string(), "AXButton");
        assert!(button.accessibilityHelp().is_some());
        let area = button.convertRect_toView(button.bounds(), None);
        let middle = (area.mid().x, SIZE.1 - area.mid().y);
        screen.click(middle);
        assert_eq!(OUTCOME.take(), Some(outcome));
        // Letting go next to the button does nothing.
        screen.mouse(NSEventType::LeftMouseDown, middle);
        screen.mouse(NSEventType::LeftMouseUp, (middle.0, middle.1 + 60.0));
        assert_eq!(OUTCOME.take(), None);
        // What a screen reader does.
        assert!(button.accessibilityPerformPress());
        assert_eq!(OUTCOME.take(), Some(outcome));
    }
}

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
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

struct Driver {
    _screen: CaptureScreen,
    window: Retained<NSWindow>,
}

impl Driver {
    fn open(mtm: MainThreadMarker, options: Options) -> Self {
        OUTCOME.set(None);
        SELECTED.set(0);
        let screen = CaptureScreen::open(mtm, shot(), options, |_, outcome| match outcome {
            Outcome::Selected => SELECTED.set(SELECTED.get() + 1),
            outcome => OUTCOME.set(Some(outcome)),
        });
        let app = NSApplication::sharedApplication(mtm);
        let window = app
            .windows()
            .iter()
            .find(|window| window.isVisible() && window.frame().size.width == SIZE.0)
            .expect("the capture screen is open");
        assert!(window.isKeyWindow(), "the capture screen has the keyboard");
        let driver = Self {
            _screen: screen,
            window,
        };
        driver.mouse(NSEventType::MouseMoved, (120.0, 120.0));
        driver.look();
        driver
    }

    fn look(&self) {
        let seconds = std::env::var("BOOMRUST_LOOK")
            .ok()
            .and_then(|s| s.parse().ok());
        if seconds.is_some() {
            println!("window {}", self.window.windowNumber());
        }
        let time = seconds.map_or(Duration::from_millis(10), Duration::from_secs_f64);
        let until = NSDate::dateWithTimeIntervalSinceNow(time.as_secs_f64());
        NSRunLoop::currentRunLoop().runUntilDate(&until);
    }

    fn mouse(&self, kind: NSEventType, at: (f64, f64)) {
        self.mouse_with(kind, at, NONE);
    }

    fn mouse_with(&self, kind: NSEventType, (x, y): (f64, f64), held: NSEventModifierFlags) {
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, NSPoint::new(x, SIZE.1 - y), held, 0.0, self.window.windowNumber(), None, 0, 1, 1.0,
        )
        .unwrap();
        if kind == NSEventType::MouseMoved {
            // Windows deliver these only through tracking areas, which need a real pointer.
            self.window.firstResponder().unwrap().mouseMoved(&event);
        } else if held != NONE {
            // The application may change such an event first.
            NSApplication::sharedApplication(self.window.mtm()).sendEvent(&event);
        } else {
            self.window.sendEvent(&event);
        }
    }

    fn drag(&self, from: (f64, f64), to: (f64, f64)) {
        self.mouse(NSEventType::LeftMouseDown, from);
        let middle = (f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1));
        self.mouse(NSEventType::LeftMouseDragged, middle);
        self.mouse(NSEventType::LeftMouseDragged, to);
        self.look();
        self.mouse(NSEventType::LeftMouseUp, to);
        self.look();
    }

    fn click(&self, at: (f64, f64)) {
        self.mouse(NSEventType::LeftMouseDown, at);
        self.mouse(NSEventType::LeftMouseUp, at);
        self.look();
    }

    fn key(&self, code: u16, text: &str, held: NSEventModifierFlags) -> Option<Outcome> {
        self.send_key(NSEventType::KeyDown, code, text, held);
        OUTCOME.take()
    }

    fn key_up(&self, code: u16, text: &str) {
        self.send_key(NSEventType::KeyUp, code, text, NONE);
    }

    fn option(&self, down: bool) {
        const OPTION: u16 = 58;
        let held = if down {
            NSEventModifierFlags::Option
        } else {
            NONE
        };
        self.send_key(NSEventType::FlagsChanged, OPTION, "", held);
        self.look();
    }

    fn send_key(&self, kind: NSEventType, code: u16, text: &str, held: NSEventModifierFlags) {
        send_key(&self.window, kind, code, text, held);
    }

    fn bar(&self) -> Retained<NSView> {
        self.window
            .contentView()
            .unwrap()
            .subviews()
            .lastObject()
            .unwrap()
    }

    fn buttons(&self) -> Vec<String> {
        let views = self.bar().subviews();
        let names = views.iter().filter_map(|view| view.accessibilityLabel());
        names.map(|name| name.to_string()).collect()
    }

    fn button(&self, name: &str) -> Retained<NSView> {
        let views = self.bar().subviews();
        let mut views = views.iter();
        let has_name = |view: &Retained<NSView>| {
            view.accessibilityLabel()
                .is_some_and(|label| label.to_string() == name)
        };
        views.find(has_name).expect(name)
    }

    fn buttons_hidden(&self) -> bool {
        self.bar().isHidden()
    }
}

fn send_key(
    window: &NSWindow,
    kind: NSEventType,
    code: u16,
    text: &str,
    held: NSEventModifierFlags,
) {
    let text = NSString::from_str(text);
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind, NSPoint::new(0.0, 0.0), held, 0.0, window.windowNumber(), None, &text, &text, false, code,
    )
    .unwrap();
    NSApplication::sharedApplication(window.mtm()).sendEvent(&event);
}

fn shot() -> Shot {
    let (width, height) = ((SIZE.0 * SCALE) as usize, (SIZE.1 * SCALE) as usize);
    let mut pixels: Vec<u8> = (0..width * height)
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
    // SAFETY: `pixels` has exactly the size described here and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).as_deref(),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    };
    let rect = |x, y, width, height| PointRect {
        x,
        y,
        width,
        height,
    };
    Shot {
        display: 1,
        image: CGBitmapContextCreateImage(context.as_deref()).unwrap(),
        frame: NSRect::new(NSPoint::new(60.0, 60.0), NSSize::new(SIZE.0, SIZE.1)),
        scale: SCALE,
        windows: vec![
            rect(100.0, 100.0, 300.0, 200.0),
            rect(500.0, 300.0, 400.0, 400.0),
        ],
    }
}
