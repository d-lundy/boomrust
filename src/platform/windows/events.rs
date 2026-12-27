//! Work for the main thread: from other threads, after a while, and from Windows itself.
//!
//! All of it arrives at one hidden window, so it also runs while a dialog or a menu is open.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    marker::PhantomData,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicIsize, Ordering},
    },
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, MSG,
            PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetTimer,
            TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DISPLAYCHANGE, WM_ENDSESSION,
            WM_HOTKEY, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

/// Shows that code runs on the main thread, which owns the windows.
#[derive(Clone, Copy)]
pub struct MainThread(PhantomData<*const ()>);

/// Call this only on the thread that `main` runs on.
pub fn main_thread() -> MainThread {
    MainThread(PhantomData)
}

const WORK: u32 = WM_APP;
/// What the taskbar icon sends.
pub const FROM_ICON: u32 = WM_APP + 1;

/// What the taskbar process does when Windows tells it something.
#[derive(Clone, Copy)]
pub struct Answers {
    pub shortcut: fn(i32),
    /// The mouse or keyboard did this with the icon, at this place.
    pub icon: fn(u32, (i32, i32)),
    /// The taskbar has started again, so the icon is gone.
    pub icon_lost: fn(),
    /// Colors or displays changed.
    pub changed: fn(),
    /// The user logs out, or the computer turns off.
    pub ending: fn(),
    /// The installer asks boomrust to quit.
    pub closing: fn(),
}

type Work = Box<dyn FnOnce()>;

static QUEUE: Mutex<VecDeque<Box<dyn FnOnce() + Send>>> = Mutex::new(VecDeque::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static ANSWERS: Cell<Option<Answers>> = const { Cell::new(None) };
    static TIMERS: RefCell<HashMap<usize, Work>> = RefCell::default();
    static LAST_TIMER: Cell<usize> = const { Cell::new(0) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// The hidden window. Null before `start`.
pub fn window() -> HWND {
    HWND(WINDOW.load(Ordering::Acquire) as *mut _)
}

pub fn instance() -> windows::Win32::Foundation::HINSTANCE {
    // SAFETY: null means this program, which is always there.
    unsafe { GetModuleHandleW(None) }.unwrap_or_default().into()
}

/// Makes a kind of window known to Windows. Doing it again changes nothing.
pub fn register_class(class: &WNDCLASSW) {
    // SAFETY: the class has a name and a procedure that live as long as the program.
    unsafe { RegisterClassW(class) };
}

pub fn start(_: MainThread, answers: Answers) -> Result<(), String> {
    const CLASS: PCWSTR = w!("boomrust.events");
    ANSWERS.set(Some(answers));
    register_class(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: instance(),
        lpszClassName: CLASS,
        ..Default::default()
    });
    // SAFETY: the class is registered, and all other arguments are plain values. A window that is
    // only for messages would not hear that the taskbar has started again.
    let window = unsafe {
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("boomrust"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance()),
            None,
        )
    };
    let window = window.map_err(|error| super::system::reason(&error))?;
    WINDOW.store(window.0 as isize, Ordering::Release);
    // Work can be there already.
    wake();
    Ok(())
}

/// Handles messages until `quit`.
pub fn run(_: MainThread) {
    let mut message = MSG::default();
    // SAFETY: `message` is valid for each call.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

pub fn quit() {
    // SAFETY: always allowed.
    unsafe { PostQuitMessage(0) };
}

fn wake() {
    let window = window();
    if !window.0.is_null() {
        // SAFETY: the window lives until the program ends. If its queue is full, the work runs
        // together with the next one.
        let _ = unsafe { PostMessageW(Some(window), WORK, WPARAM(0), LPARAM(0)) };
    }
}

/// Runs `work` on the main thread, once it is free.
pub fn run_soon(work: impl FnOnce() + Send + 'static) {
    let mut queue = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
    queue.push_back(Box::new(work));
    drop(queue);
    wake();
}

/// Call this on the main thread, after `start`.
pub fn after(milliseconds: u32, work: impl FnOnce() + 'static) {
    let id = LAST_TIMER.get() + 1;
    LAST_TIMER.set(id);
    TIMERS.with_borrow_mut(|timers| timers.insert(id, Box::new(work)));
    // SAFETY: the window belongs to this thread, and no function is given.
    unsafe { SetTimer(Some(window()), id, milliseconds, None) };
}

fn run_queue() {
    loop {
        let next = {
            let mut queue = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
            queue.pop_front()
        };
        let Some(work) = next else { return };
        work();
    }
}

extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let answers = ANSWERS.get();
    match (message, answers) {
        (WORK, _) => run_queue(),
        (WM_TIMER, _) => {
            // SAFETY: the timer belongs to this window.
            let _ = unsafe { KillTimer(Some(window), wparam.0) };
            let work = TIMERS.with_borrow_mut(|timers| timers.remove(&wparam.0));
            if let Some(work) = work {
                work();
            }
        }
        (WM_HOTKEY, Some(answers)) => (answers.shortcut)(wparam.0 as i32),
        (FROM_ICON, Some(answers)) => {
            // Version 4 of the icon's messages: what happened is in the low half.
            (answers.icon)(lparam.0 as u32 & 0xffff, point(wparam.0 as isize));
        }
        (WM_DISPLAYCHANGE | WM_SETTINGCHANGE, Some(answers)) => (answers.changed)(),
        (WM_CLOSE, Some(answers)) => {
            (answers.closing)();
            return LRESULT(0);
        }
        (WM_ENDSESSION, Some(answers)) if wparam.0 != 0 => (answers.ending)(),
        (message, Some(answers)) if message == TASKBAR_CREATED.get() => (answers.icon_lost)(),
        _ => {}
    }
    // SAFETY: passes on exactly what arrived.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Two signed numbers in one, as Windows sends places. They are negative on some displays.
pub fn point(both: isize) -> (i32, i32) {
    (
        i32::from(both as u16 as i16),
        i32::from((both >> 16) as u16 as i16),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_left_of_the_first_display_are_negative() {
        assert_eq!(point(0x0010_fff0), (-16, 16));
        assert_eq!(point(0xffff_0001_u32 as isize), (1, -1));
    }
}
