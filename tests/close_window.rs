//! Closes a real window, as its button does. boomrust must not take that for a crash. Presses the
//! buttons of a window as tools for accessibility do.
#![cfg(windows)]

use std::{
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        },
        UI::{
            Accessibility::{
                CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Descendants,
                UIA_InvokePatternId, UIA_NamePropertyId,
            },
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
                IsZoomed, PostMessageW, SW_RESTORE, ShowWindow, WM_CLOSE,
            },
        },
    },
    core::BOOL,
};

struct Search {
    process: u32,
    found: Option<HWND>,
}

unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
    // SAFETY: `window_of` waits for this and passes its own `Search`.
    let search = unsafe { &mut *(search.0 as *mut Search) };
    let mut process = 0;
    // SAFETY: the window comes from Windows, and the pointer is valid during the call.
    let is_visible = unsafe {
        GetWindowThreadProcessId(window, Some(&raw mut process));
        IsWindowVisible(window).as_bool()
    };
    if process == search.process && is_visible {
        search.found = Some(window);
    }
    true.into()
}

fn window_of(process: u32) -> Option<HWND> {
    let mut search = Search {
        process,
        found: None,
    };
    // SAFETY: `look` runs only during this call.
    unsafe { EnumWindows(Some(look), LPARAM(&raw mut search as isize)) }.unwrap();
    search.found
}

/// Opens the settings. They stay open as long as the child has its input.
fn open(data: &std::path::Path) -> (Child, HWND) {
    let child = Command::new(env!("CARGO_BIN_EXE_boomrust"))
        .args(["--window", "settings"])
        .env("BOOMRUST_DATA", data)
        // Without the taskbar process at the other end, the window would close by itself.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let window = loop {
        if let Some(window) = window_of(child.id()) {
            break window;
        }
        assert!(start.elapsed().as_secs() < 30, "no window opened");
        sleep(Duration::from_millis(50));
    };
    sleep(Duration::from_millis(1000));
    (child, window)
}

#[test]
fn a_closed_window_ends_without_an_error() {
    let data = tempfile::tempdir().unwrap();
    // The error did not come every time.
    for round in 1..=6 {
        let (mut child, window) = open(data.path());
        let _input = child.stdin.take();
        // SAFETY: a plain message.
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "round {round}: {status}");
    }
}

/// Finds a button by its name and invokes it.
fn press(automation: &IUIAutomation, window: HWND, name: &str) {
    let start = Instant::now();
    loop {
        // SAFETY: plain calls to Windows, with values that live until they are done.
        let pressed = unsafe {
            automation.ElementFromHandle(window).and_then(|root| {
                let name = automation.CreatePropertyCondition(UIA_NamePropertyId, &name.into())?;
                let button = root.FindFirst(TreeScope_Descendants, &name)?;
                button
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke()
            })
        };
        match pressed {
            Ok(()) => return,
            // Closing can be done before Windows has an answer for us.
            // SAFETY: Windows only looks whether there is such a window.
            Err(_) if name == "Close window" && !unsafe { IsWindow(Some(window)) }.as_bool() => {
                return;
            }
            // The first question turns accessibility on, so the names come a little later.
            Err(error) => assert!(start.elapsed().as_secs() < 10, "{name}: {error}"),
        }
        sleep(Duration::from_millis(100));
    }
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed().as_secs() < 10, "{what}");
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn tools_for_accessibility_press_the_buttons_of_the_window() {
    let data = tempfile::tempdir().unwrap();
    // SAFETY: plain calls to Windows, about a window that is open until the end.
    let automation: IUIAutomation = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
    };
    let (mut child, window) = open(data.path());
    let _input = child.stdin.take();
    // SAFETY: as above.
    let is_maximized = || unsafe { IsZoomed(window).as_bool() };
    // SAFETY: as above.
    let is_minimized = || unsafe { IsIconic(window).as_bool() };
    press(&automation, window, "Maximize");
    wait_until("Maximize", is_maximized);
    press(&automation, window, "Restore");
    wait_until("Restore", || !is_maximized());
    press(&automation, window, "Minimize");
    wait_until("Minimize", is_minimized);
    // SAFETY: as above.
    let _ = unsafe { ShowWindow(window, SW_RESTORE) };
    wait_until("open again", || !is_minimized());
    press(&automation, window, "Close window");
    assert!(child.wait().unwrap().success());
}
