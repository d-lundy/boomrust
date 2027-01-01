//! The icon in the taskbar and its menu.

use std::{
    cell::{Cell, RefCell},
    time::SystemTime,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP},
        UI::{
            HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON,
                HMENU, ICONINFO, MENU_ITEM_FLAGS, MENUITEMINFOW, MF_CHECKED, MF_GRAYED, MF_POPUP,
                MF_SEPARATOR, MF_STRING, MIIM_BITMAP, PostMessageW, SM_CXSMICON, SetMenuItemInfoW,
                TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                WM_CONTEXTMENU, WM_NULL,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{
    dialog::come_forward,
    events::{self, FROM_ICON},
    system::{user_number, wide},
};
use crate::core::{
    awake::{self, Awake, Clock, Length, Wish},
    color::{Lines, swatch},
    document::Color,
    mark,
    recording::time_text,
    settings::{Settings, Switch, Tools},
    timer::{self, Span, Timer},
    update::Stage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Capture,
    CaptureIn(u32),
    /// Also stops a recording.
    Record,
    PickColor,
    /// Copies one of the last colors again.
    CopyColor(usize),
    /// Copies the contrast of the last two colors.
    CopyContrast,
    /// Measures something on the screen.
    Measure,
    CopyText,
    /// Changes the text on the clipboard.
    ChangeText,
    /// Shows which programs have a port open.
    Ports,
    /// Compares a file with its SHA-256.
    Check,
    /// Gives files new names.
    Rename,
    /// Makes a password.
    Password,
    /// Starts a timer, or stops it.
    Timer(timer::Wish),
    /// Saves pictures in another format or size.
    Convert,
    /// Finds a program and starts it.
    Search,
    /// Shows saved texts.
    Snippets,
    /// Shows what the computer is busy with.
    Monitor,
    /// Draws on the screen, or ends it.
    Draw,
    /// Shows what was copied before.
    History,
    /// Shows the last captures.
    Recent,
    Trim,
    ClearHistory,
    Awake(Wish),
    /// Until the time of day from the settings.
    AwakeUntil,
    OpenImage,
    EditClipboard,
    ShowLastSaved,
    /// Takes all pinned pictures away.
    ClosePins,
    /// The settings, with the page of the tools.
    Tools,
    /// The main window.
    Home,
    Settings,
    /// Gets the newer version that was found.
    Update,
    Quit,
    /// Turns this off if it is on, and the other way around.
    Switch(Switch),
}

/// What people change often enough to have it here too.
const SWITCHES: [(Switch, &str); 5] = [
    (Switch::HighlightWindows, "Highlight Windows"),
    (Switch::Magnifier, "Show Magnifier"),
    (Switch::Pointer, "Include Mouse Pointer"),
    (Switch::Confirmations, "Confirm Copies and Saves"),
    (Switch::Sounds, "Play Sound"),
];

/// Windows builds the menu each time it opens, so between that it needs no memory.
pub struct Tray {
    run: fn(Command),
    icon: Cell<HICON>,
    recorded: Cell<Option<u64>>,
    /// Whether a page is being captured while the user scrolls.
    scrolls: Cell<bool>,
    /// Whether the user draws on the screen.
    draws: Cell<bool>,
    awake: Cell<Option<Awake>>,
    timer: Cell<Option<Timer>>,
    /// The time of day that the menu offers.
    awake_until: Cell<Clock>,
    colors: RefCell<Lines>,
    has_last_saved: Cell<bool>,
    can_trim: Cell<bool>,
    has_pins: Cell<bool>,
    switches: RefCell<[bool; 5]>,
    update: RefCell<Option<(String, bool)>>,
    tools: Cell<Tools>,
}

const ID: u32 = 1;

impl Tray {
    /// `run` is called on the main thread, after `events::start`.
    pub fn new(run: fn(Command)) -> Result<Self, String> {
        let tray = Self {
            run,
            icon: Cell::default(),
            recorded: Cell::default(),
            scrolls: Cell::default(),
            draws: Cell::default(),
            awake: Cell::default(),
            timer: Cell::default(),
            awake_until: Cell::default(),
            colors: RefCell::default(),
            has_last_saved: Cell::default(),
            can_trim: Cell::default(),
            has_pins: Cell::default(),
            switches: RefCell::default(),
            update: RefCell::default(),
            tools: Cell::default(),
        };
        tray.show();
        Ok(tray)
    }

    /// Adds the icon. At login the taskbar may not be there yet. It says so when it is, and then
    /// this runs again.
    pub fn show(&self) {
        self.set_icon();
        let mut data = self.data();
        // SAFETY: the structure knows its size, and the window lives as long as the program.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    /// The colors or the size may have changed.
    pub fn update(&self) {
        self.set_icon();
        // SAFETY: as above.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data()) };
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: events::window(),
            uID: ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: FROM_ICON,
            hIcon: self.icon.get(),
            ..Default::default()
        };
        let tip = match self.recorded.get() {
            Some(seconds) => format!("boomrust is recording, {}", time_text(seconds)),
            None if self.awake.get().is_some() => "boomrust keeps the computer awake".into(),
            None => "boomrust".into(),
        };
        for (to, from) in data.szTip.iter_mut().zip(wide(tip)) {
            *to = from;
        }
        data
    }

    fn set_icon(&self) {
        let color = match self.recorded.get() {
            Some(_) => [232, 60, 60],
            None if is_taskbar_light() => [24, 24, 27],
            None => [255; 3],
        };
        let old = self
            .icon
            .replace(icon(color, self.awake.get().is_some()).unwrap_or_default());
        if !old.is_invalid() {
            // SAFETY: made below, and the taskbar has a copy of its own.
            let _ = unsafe { DestroyIcon(old) };
        }
    }

    /// Something happened with the icon.
    pub fn answer(&self, message: u32, at: (i32, i32)) -> Option<Request> {
        // The keyboard sends the first one with its lowest bit set.
        let is_wanted = matches!(message, WM_CONTEXTMENU) || message & !1 == NIN_SELECT;
        is_wanted.then(|| Request {
            run: self.run,
            at,
            is_recording: self.recorded.get().is_some(),
            scrolls: self.scrolls.get(),
            draws: self.draws.get(),
            awake: self.awake.get(),
            timer: self.timer.get(),
            awake_until: self.awake_until.get(),
            colors: self.colors.borrow().clone(),
            has_last_saved: self.has_last_saved.get(),
            can_trim: self.can_trim.get(),
            has_pins: self.has_pins.get(),
            switches: *self.switches.borrow(),
            update: self.update.borrow().clone(),
            tools: self.tools.get(),
        })
    }

    /// Shows how long a recording has been running, or that there is none.
    pub fn show_recording(&self, seconds: Option<u64>) {
        self.recorded.set(seconds);
        self.update();
    }

    /// While a page is captured, the line for captures finishes that. The menu is made when it opens.
    pub fn show_scrolling(&self, scrolls: bool) {
        self.scrolls.set(scrolls);
    }

    /// The line that starts drawing also ends it.
    pub fn show_drawing(&self, is_on: bool) {
        self.draws.set(is_on);
    }

    /// The menu shows how long the timer still runs. It is made each time it opens.
    pub fn show_timer(&self, timer: Option<Timer>) {
        self.timer.set(timer);
    }

    /// Shows that the computer is kept awake, or that it is not.
    pub fn show_awake(&self, awake: Option<Awake>) {
        self.awake.set(awake);
        self.update();
    }

    /// Checks what is on.
    pub fn show_switches(&self, settings: &Settings) {
        self.awake_until.set(settings.awake_until);
        *self.switches.borrow_mut() = SWITCHES.map(|(switch, _)| settings.is_on(switch));
    }

    /// The colors that were picked last.
    pub fn show_colors(&self, colors: Lines) {
        *self.colors.borrow_mut() = colors;
    }

    /// The menu has only what the tools that are on can do.
    pub fn show_tools(&self, tools: Tools) {
        self.tools.set(tools);
    }

    /// Tells about a newer version, at the top of the menu.
    pub fn show_update(&self, stage: &Stage) {
        *self.update.borrow_mut() = stage.menu_line();
    }

    pub fn enable_close_pins(&self, on: bool) {
        self.has_pins.set(on);
    }

    /// Whether there is a recording that can be trimmed.
    pub fn enable_trim(&self, on: bool) {
        self.can_trim.set(on);
    }

    pub fn enable_last_saved(&self) {
        self.has_last_saved.set(true);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: as in `show`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon.get());
        }
    }
}

/// A menu that is about to open. Messages keep arriving while it is open, so it must not hold on
/// to the app's state.
pub struct Request {
    run: fn(Command),
    at: (i32, i32),
    is_recording: bool,
    scrolls: bool,
    draws: bool,
    awake: Option<Awake>,
    timer: Option<Timer>,
    awake_until: Clock,
    colors: Lines,
    has_last_saved: bool,
    can_trim: bool,
    has_pins: bool,
    switches: [bool; 5],
    update: Option<(String, bool)>,
    tools: Tools,
}

impl Request {
    pub fn open(self) {
        let mut commands = Vec::new();
        // The menu shows them, but does not own them.
        let mut squares = Vec::new();
        let Some(menu) = self.menu(&mut commands, &mut squares) else {
            return;
        };
        let window = events::window();
        // SAFETY: the menu is valid until it is destroyed, together with the menus inside it.
        let chosen = unsafe {
            // Else the menu gets no keys, and stays when the user clicks somewhere else.
            come_forward(window);
            let how = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenu(menu, how, self.at.0, self.at.1, None, window, None);
            let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            for square in squares {
                let _ = DeleteObject(square.into());
            }
            chosen.0
        };
        if let Some(command) = (chosen as usize)
            .checked_sub(1)
            .and_then(|at| commands.get(at))
        {
            (self.run)(*command);
        } else {
            give_back_focus(window);
        }
    }

    fn menu(&self, commands: &mut Vec<Command>, squares: &mut Vec<HBITMAP>) -> Option<HMENU> {
        let mut add = |menu: HMENU, title: &str, state: MENU_ITEM_FLAGS, command: Command| {
            commands.push(command);
            let title = wide(title);
            // SAFETY: the menu is valid, and Windows copies the title.
            let _ = unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | state,
                    commands.len(),
                    PCWSTR(title.as_ptr()),
                )
            };
        };
        let usable = |on: bool| if on { MF_STRING } else { MF_GRAYED };
        // SAFETY: the menus inside belong to the outer one, which `open` destroys.
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let line = || {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            };
            if let Some((text, is_usable)) = &self.update {
                add(menu, text, usable(*is_usable), Command::Update);
            }
            let Tools {
                screenshots,
                recent_captures,
                recording,
                color_picker,
                copy_text,
                clipboard_history,
                change_text,
                port_finder,
                convert_pictures,
                screen_ruler,
                quick_search,
                text_snippets,
                system_monitor,
                draw_on_screen,
                // It has no line, because the menu itself is in front then.
                snap_windows: _,
                file_check,
                rename_files,
                password_maker,
                timer,
                keep_awake,
                // Only the main window has it.
                list_captures: _,
            } = self.tools;
            add(menu, "Open &boomrust", MF_STRING, Command::Home);
            line();
            // One line for each tool, in the same order as in Settings.
            if change_text {
                add(menu, "Chan&ge Copied Text", MF_STRING, Command::ChangeText);
            }
            if clipboard_history {
                add(menu, "Clipboard &History", MF_STRING, Command::History);
            }
            if color_picker {
                add(menu, "Pic&k a Color", MF_STRING, Command::PickColor);
            }
            if convert_pictures {
                add(menu, "Con&vert Pictures…", MF_STRING, Command::Convert);
            }
            if copy_text {
                add(menu, "Copy Te&xt from Screen", MF_STRING, Command::CopyText);
            }
            if draw_on_screen {
                let title = if self.draws {
                    "Stop &Drawing"
                } else {
                    "&Draw on Screen"
                };
                add(menu, title, MF_STRING, Command::Draw);
            }
            if file_check {
                add(menu, "Check &a File…", MF_STRING, Command::Check);
            }
            if keep_awake && let Ok(lengths) = CreatePopupMenu() {
                if self.awake.is_some() {
                    add(lengths, "&Stop", MF_STRING, Command::Awake(Wish::Stop));
                    let _ = AppendMenuW(lengths, MF_SEPARATOR, 0, None);
                }
                let start = |length| Command::Awake(Wish::Start(length));
                let until = format!("Un&til {}", self.awake_until);
                for (title, command) in [
                    ("&1 Hour", start(Length::Hour)),
                    ("&2 Hours", start(Length::TwoHours)),
                    (&until, Command::AwakeUntil),
                    ("&Until I Stop It", start(Length::UntilStopped)),
                ] {
                    add(lengths, title, MF_STRING, command);
                }
                // The menu is made each time it opens, so the time is right.
                let title =
                    awake::title(self.awake, SystemTime::now()).replacen("wake", "&wake", 1);
                let title = wide(title);
                let _ = AppendMenuW(menu, MF_POPUP, lengths.0 as usize, PCWSTR(title.as_ptr()));
            }
            if password_maker {
                add(menu, "Make a Passw&ord", MF_STRING, Command::Password);
            }
            if port_finder {
                add(menu, "Open &Ports", MF_STRING, Command::Ports);
            }
            if quick_search {
                add(menu, "Q&uick Search", MF_STRING, Command::Search);
            }
            if rename_files {
                add(menu, "Rename &Files…", MF_STRING, Command::Rename);
            }
            if text_snippets {
                add(menu, "Text S&nippets", MF_STRING, Command::Snippets);
            }
            if system_monitor {
                add(menu, "System Mon&itor", MF_STRING, Command::Monitor);
            }
            if timer && let Ok(times) = CreatePopupMenu() {
                if self.timer.is_some() {
                    add(times, "&Stop", MF_STRING, Command::Timer(timer::Wish::Stop));
                    let _ = AppendMenuW(times, MF_SEPARATOR, 0, None);
                }
                for span in Span::USUAL {
                    let start = Command::Timer(timer::Wish::Start(span));
                    add(times, &span.to_string(), MF_STRING, start);
                }
                let title = timer::title(self.timer, SystemTime::now()).replacen("er", "&er", 1);
                let title = wide(title);
                let _ = AppendMenuW(menu, MF_POPUP, times.0 as usize, PCWSTR(title.as_ptr()));
            }
            if recording {
                let record = if self.is_recording {
                    "Stop &Recording"
                } else {
                    "&Record"
                };
                add(menu, record, usable(!self.scrolls), Command::Record);
            }
            if screen_ruler {
                add(menu, "&Measure the Screen", MF_STRING, Command::Measure);
            }
            let capture = usable(!self.is_recording && !self.scrolls);
            if screenshots {
                let (title, look) = if self.scrolls {
                    ("&Finish Scrolling", MF_STRING)
                } else {
                    ("&Capture", capture)
                };
                add(menu, title, look, Command::Capture);
            }
            if self.tools.have_lines() {
                line();
            }
            // What else they can do.
            if clipboard_history {
                add(
                    menu,
                    "Clear Clipboard Histor&y",
                    MF_STRING,
                    Command::ClearHistory,
                );
            }
            if color_picker && let Ok(last) = CreatePopupMenu() {
                for (at, (title, color)) in (0..).zip(&self.colors.colors) {
                    add(last, title, MF_STRING, Command::CopyColor(at));
                    let square = square(*color);
                    let picture = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: MIIM_BITMAP,
                        hbmpItem: square,
                        ..Default::default()
                    };
                    let _ = SetMenuItemInfoW(last, at as u32, true, &picture);
                    squares.push(square);
                }
                if let Some(contrast) = &self.colors.contrast {
                    let _ = AppendMenuW(last, MF_SEPARATOR, 0, None);
                    add(last, contrast, MF_STRING, Command::CopyContrast);
                }
                let look = MF_POPUP | usable(!self.colors.colors.is_empty());
                let _ = AppendMenuW(menu, look, last.0 as usize, w!("Last C&olors"));
            }
            if recording {
                let trim = usable(self.can_trim);
                add(menu, "E&dit Last Recording…", trim, Command::Trim);
            }
            if recent_captures {
                add(menu, "Rece&nt Captures", MF_STRING, Command::Recent);
            }
            if screenshots && let Ok(more) = CreatePopupMenu() {
                for (seconds, title) in [
                    (3, "Capture After &3 Seconds"),
                    (5, "Capture After &5 Seconds"),
                    (10, "Capture After &10 Seconds"),
                ] {
                    add(more, title, capture, Command::CaptureIn(seconds));
                }
                let _ = AppendMenuW(more, MF_SEPARATOR, 0, None);
                add(more, "&Open Image…", MF_STRING, Command::OpenImage);
                let clipboard = "&Edit Clipboard Image";
                add(more, clipboard, MF_STRING, Command::EditClipboard);
                let pins = usable(self.has_pins);
                add(more, "Close &Pinned Pictures", pins, Command::ClosePins);
                let _ = AppendMenuW(more, MF_SEPARATOR, 0, None);
                for (is_on, (switch, title)) in self.switches.into_iter().zip(SWITCHES) {
                    let state = if is_on { MF_CHECKED } else { MF_STRING };
                    add(more, title, state, Command::Switch(switch));
                }
                let _ = AppendMenuW(menu, MF_POPUP, more.0 as usize, w!("Scr&eenshots"));
            }
            if self.tools.saves() {
                let last = usable(self.has_last_saved);
                add(menu, "Show &Last Saved File", last, Command::ShowLastSaved);
            }
            if self.tools.saves() || clipboard_history || color_picker {
                line();
            }
            add(menu, "&Tools…", MF_STRING, Command::Tools);
            add(menu, "&Settings…", MF_STRING, Command::Settings);
            line();
            add(menu, "&Quit boomrust", MF_STRING, Command::Quit);
            Some(menu)
        }
    }
}

/// For people who came with the keyboard.
fn give_back_focus(window: HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ID,
        ..Default::default()
    };
    // SAFETY: the structure knows its size.
    let _ = unsafe { Shell_NotifyIconW(NIM_SETFOCUS, &data) };
}

fn is_taskbar_light() -> bool {
    user_number(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
    ) == Some(1)
}

/// A small square in the color, for a menu.
fn square(color: Color) -> HBITMAP {
    // SAFETY: the bitmap copies the pixels, and there are as many as it needs.
    unsafe {
        let side = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).clamp(16, 256);
        let mut pixels = swatch(color, side as u32);
        for [r, _, b, _] in pixels.as_chunks_mut::<4>().0 {
            std::mem::swap(r, b);
        }
        CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast()))
    }
}

/// boomrust's mark, the same as in the app icon. It has a dot while the computer is kept awake.
fn icon([r, g, b]: [u8; 3], has_dot: bool) -> Option<HICON> {
    // SAFETY: plain values. The icon has copies of both pictures, so they are freed.
    unsafe {
        let side = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).clamp(16, 256);
        let draw = if has_dot {
            mark::draw_with_dot
        } else {
            mark::draw
        };
        let pixels: Vec<[u8; 4]> = draw(side as u32)
            .into_iter()
            .map(|opacity| [b, g, r, opacity])
            .collect();
        // Not used when the picture has an opacity, but it must be there.
        let empty = vec![0u8; (side as usize).div_ceil(16) * 2 * side as usize];
        let color = CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast()));
        let mask = CreateBitmap(side, side, 1, 1, Some(empty.as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemInfoW, GetSubMenu};

    use super::*;

    #[test]
    fn the_last_colors_are_a_menu_with_pictures() {
        let request = Request {
            run: |_| {},
            at: (0, 0),
            is_recording: false,
            scrolls: false,
            draws: false,
            awake: None,
            timer: None,
            awake_until: Clock::default(),
            colors: Lines {
                colors: vec![("#FF0000".into(), [255, 0, 0]), ("#000000".into(), [0; 3])],
                contrast: Some("Contrast".into()),
            },
            has_last_saved: false,
            can_trim: false,
            has_pins: false,
            switches: [false; 5],
            update: None,
            tools: Tools {
                color_picker: true,
                ..Tools::default()
            },
        };
        let (mut commands, mut squares) = (Vec::new(), Vec::new());
        let menu = request.menu(&mut commands, &mut squares).unwrap();
        // SAFETY: the menu is valid until it is destroyed here.
        unsafe {
            // Open boomrust, a line, Pick a Color, a line, Last Colors.
            let last = GetSubMenu(menu, 4);
            assert_eq!(GetMenuItemCount(Some(last)), 4);
            let mut picture = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP,
                ..Default::default()
            };
            GetMenuItemInfoW(last, 1, true, &mut picture).unwrap();
            assert_eq!(picture.hbmpItem, squares[1]);
            DestroyMenu(menu).unwrap();
            for square in squares {
                assert!(DeleteObject(square.into()).as_bool());
            }
        }
        let copied = [
            Command::CopyColor(0),
            Command::CopyColor(1),
            Command::CopyContrast,
        ];
        assert_eq!(commands[2..5], copied);
    }
}
