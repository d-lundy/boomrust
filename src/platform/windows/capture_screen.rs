//! The capture screen, drawn with GDI.
//!
//! The picture stays in memory twice, as it is and dimmed. A change copies the parts that look
//! different now into a third picture, draws lines and text there, and then shows it. So nothing
//! flickers. Everything is in real pixels, counted from the display's top left.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, COLORONCOLOR, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY,
            ScreenToClient, SetStretchBltMode, StretchBlt, UpdateWindow,
        },
        UI::{
            Controls::{
                DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, TOOLTIPS_CLASSW, TTF_IDISHWND,
                TTF_SUBCLASS, TTM_ADDTOOLW, TTTOOLINFOW, WM_MOUSELEAVE,
            },
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_MENU,
                VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                BS_OWNERDRAW, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow,
                GWLP_USERDATA, GetForegroundWindow, GetNextDlgTabItem, GetWindowLongPtrW, HMENU,
                IDC_CROSS, IsWindow, LoadCursorW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOSIZE,
                SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
                ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CAPTURECHANGED, WM_COMMAND,
                WM_DISPLAYCHANGE, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
                WM_RBUTTONDOWN, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_CHILD,
                WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
                WS_TABSTOP,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{
    MainThread,
    capture::{self, Shot},
    dialog::come_forward,
    events::{self, instance, register_class},
    main_thread,
    paint::{self, Canvas, Font, LETTERS, SIGNS, Shape},
    system::wide,
    timing,
};
use crate::core::{
    color::ColorFormat,
    document::Color,
    parts::parts_at,
    picture::Picture,
    ruler::{self, size_text},
    selection::{self, PixelRect, PointRect},
    settings::Switch,
    shortcut::Then,
};

// Sizes in the units of a display at 100%.
const LABEL_FONT_SIZE: f64 = 12.0;
const LABEL_HEIGHT: f64 = 20.0;
const LABEL_GAP: f64 = 6.0;
/// The magnifier shows this many pixels in each direction, this many times larger.
const MAGNIFIER_PIXELS: i32 = 15;
const MAGNIFIER_ZOOM: f64 = 8.0;
/// How much darker the screen gets around the selection.
const DIMMED: f32 = 0.4;
/// A press that moves less than this is a click.
const DRAG_START: f64 = 3.0;

// The dark colors of docs/design.md, because everything here lies on a dimmed picture.
const RAISED: [u8; 3] = [0x2a, 0x2a, 0x30];
const CONTROL: [u8; 3] = [0x3f, 0x3f, 0x45];
const HOVER: [u8; 3] = [0x48, 0x48, 0x4d];
const TEXT: [u8; 3] = [0xf4, 0xf4, 0xf6];
const ACCENT: [u8; 3] = [0x2f, 0x6f, 0xeb];
const FOCUS: [u8; 3] = [0x7d, 0xb0, 0xff];
const WHITE: [u8; 3] = [255; 3];
/// The ruler, and the pixel in the middle of the magnifier.
const RED: [u8; 3] = [255, 51, 51];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Something is selected. The user still has to say what to do with it.
    Selected,
    Cancel,
    Copy(PixelRect),
    Save(PixelRect),
    CopyAndSave(PixelRect),
    Edit(PixelRect),
    /// Keep it on top of all windows.
    Pin(PixelRect),
    /// Record a video of this area.
    Record(PixelRect),
    /// Follow it while the user scrolls, and make one long picture.
    Scroll(PixelRect),
    /// Copy the text or the QR code in it.
    Text(PixelRect),
    /// Copy the color of one pixel.
    Color(Color),
    /// How large something is.
    Measure(PixelRect),
    /// The user turned this on or off. The capture goes on.
    Switched(Switch, bool),
}

type Done = fn(MainThread, Outcome);

/// What the user turned on.
#[derive(Clone, Copy)]
pub struct Options {
    pub highlight_windows: bool,
    pub magnifier: bool,
    /// Whether the buttons are icons.
    pub icon_buttons: bool,
    /// Whether an area can be recorded from here.
    pub can_record: bool,
    pub can_scroll: bool,
    pub then: Then,
    /// How a color is written.
    pub colors: ColorFormat,
    /// How many pixels the ruler counts as one.
    pub ruler_scale: f64,
    /// The area that was selected last time on this display.
    pub last: Option<PixelRect>,
}

pub struct CaptureScreen {
    window: HWND,
    view: Rc<View>,
    /// What the user was working in.
    before: Cell<HWND>,
}

const CLASS: PCWSTR = w!("boomrust.capture");
const NAME: PCWSTR =
    w!("Frozen screen. Drag to select an area, or click a window. With Alt, click a part of it.");

impl CaptureScreen {
    pub fn open(_: MainThread, shot: Shot, options: Options, done: Done) -> Result<Self, String> {
        let failed = || "Windows could not open the capture screen.".to_string();
        let area = shot.display.area;
        let view = Rc::new(View::new(shot, options, done).ok_or_else(failed)?);
        // SAFETY: the class has a procedure for exactly this data, which `Drop` takes back.
        unsafe {
            let before = GetForegroundWindow();
            register_class(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT,
                CLASS,
                NAME,
                WS_POPUP | WS_CLIPCHILDREN,
                area.x as i32,
                area.y as i32,
                area.width as i32,
                area.height as i32,
                None,
                None,
                Some(instance()),
                Some(Rc::as_ptr(&view).cast()),
            )
            .map_err(|_| failed())?;
            view.window.set(window);
            let screen = Self {
                window,
                view,
                before: Cell::new(before),
            };
            screen.view.add_buttons();
            timing::mark("window ready");
            screen.view.get_picture()?;
            screen.view.select(None);
            // Mouse movement may not come for a while, so show what is under the pointer now.
            let (x, y) = capture::pointer();
            let at = (f64::from(x) - area.x, f64::from(y) - area.y);
            screen.view.point_at(at);
            screen.show();
            Ok(screen)
        }
    }

    fn show(&self) {
        // SAFETY: the window is valid.
        unsafe {
            // Paints before anything else can happen.
            let _ = ShowWindow(self.window, SW_SHOWNA);
            let _ = UpdateWindow(self.window);
            come_forward(self.window);
            let _ = SetFocus(Some(self.window));
        }
    }

    pub fn shot(&self) -> &Shot {
        &self.view.shot
    }

    /// Takes the window off the screen, for example while a dialog is open.
    pub fn hide(&self) {
        // SAFETY: the window is valid, and Windows checks the other one.
        unsafe {
            let was_in_front = GetForegroundWindow() == self.window;
            let _ = ShowWindow(self.window, SW_HIDE);
            let before = self.before.get();
            if was_in_front && IsWindow(Some(before)).as_bool() {
                let _ = SetForegroundWindow(before);
            }
        }
    }

    pub fn show_again(&self) {
        // SAFETY: no arguments.
        self.before.set(unsafe { GetForegroundWindow() });
        self.show();
    }

    /// For tests.
    pub fn window(&self) -> HWND {
        self.window
    }

    /// For tests.
    pub fn selection(&self) -> Option<PixelRect> {
        self.view.selection.get()
    }
}

impl Drop for CaptureScreen {
    fn drop(&mut self) {
        self.hide();
        // SAFETY: made on this thread. The window must not see the data after this.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
        }
    }
}

/// What the mouse button is doing.
#[derive(Clone, Copy)]
enum Press {
    Up,
    /// Pressed here, but not moved far enough to be a drag.
    Click((f64, f64)),
    Drag((f64, f64)),
}

/// The parts of the window under the pointer, while Alt is down.
#[derive(Default)]
struct Parts {
    /// Whether the user wants a part.
    is_on: bool,
    /// Where the window is, and how it looks.
    window: Option<(PixelRect, Picture)>,
    /// From the largest to the smallest.
    found: Vec<PixelRect>,
    /// How many steps larger than the smallest one.
    larger: usize,
    /// How far the user has scrolled towards the next step.
    scrolled: f64,
}

/// Title, sign, keys, and what pressing it does.
type Button = (&'static str, &'static str, &'static str, fn(&View));

const BUTTONS: [Button; 7] = [
    ("Copy", "\u{e8c8}", "Enter or Ctrl+C", |view| {
        view.finish_with(Outcome::Copy)
    }),
    ("Save", "\u{e74e}", "Ctrl+S", |view| {
        view.finish_with(Outcome::Save)
    }),
    ("Edit", "\u{e70f}", "Ctrl+E", |view| {
        view.finish_with(Outcome::Edit)
    }),
    ("Pin", "\u{e718}", "Ctrl+P", |view| {
        view.finish_with(Outcome::Pin)
    }),
    ("Scroll", "\u{ec8f}", "Ctrl+L", |view| {
        view.finish_with(Outcome::Scroll)
    }),
    ("Record", "\u{e7c8}", "Ctrl+R", |view| {
        view.finish_with(Outcome::Record)
    }),
    ("Cancel", "\u{e711}", "Esc", |view| {
        view.finish(Outcome::Cancel)
    }),
];

/// The first button's number. The others follow.
const FIRST_BUTTON: usize = 100;

/// Where the magnifier is, the pixel in its middle, and its color.
type Magnified = (RECT, (i32, i32), Color);

type Room = (PixelRect, [PixelRect; 6]);

struct View {
    window: Cell<HWND>,
    shot: Shot,
    dimmed: RefCell<Canvas>,
    /// What the window shows.
    back: RefCell<Canvas>,
    options: Options,
    highlights: Cell<bool>,
    magnifies: Cell<bool>,
    /// How much larger than usual everything is.
    scale: f64,
    pixels: (u32, u32),
    press: Cell<Press>,
    /// Where the pointer is.
    pointer: Cell<(f64, f64)>,
    /// While Space is down, a drag moves the whole selection.
    holds_space: Cell<bool>,
    selection: Cell<Option<PixelRect>>,
    /// What the ruler measures around the pointer, and the lines that show it.
    room: Cell<Option<Room>>,
    parts: RefCell<Parts>,
    font: Font,
    button_font: Font,
    sign_font: Font,
    hint: (RECT, String),
    label: RefCell<Option<(RECT, String)>>,
    /// The window or part under the pointer.
    window_mark: Cell<Option<RECT>>,
    magnifier: Cell<Option<Magnified>>,
    /// Where the buttons are, once they show.
    bar: Cell<Option<RECT>>,
    bar_size: Cell<(i32, i32)>,
    buttons: RefCell<Vec<HWND>>,
    hovered: Cell<HWND>,
    done: Done,
}

fn rect(at: PointRect) -> RECT {
    RECT {
        left: at.x.round() as i32,
        top: at.y.round() as i32,
        right: (at.x + at.width).round() as i32,
        bottom: (at.y + at.height).round() as i32,
    }
}

fn whole_rect(area: PixelRect) -> RECT {
    rect(area.to_points(1.0))
}

fn grown(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left - by,
        top: area.top - by,
        right: area.right + by,
        bottom: area.bottom + by,
    }
}

fn common(one: RECT, other: RECT) -> Option<RECT> {
    let both = RECT {
        left: one.left.max(other.left),
        top: one.top.max(other.top),
        right: one.right.min(other.right),
        bottom: one.bottom.min(other.bottom),
    };
    (both.left < both.right && both.top < both.bottom).then_some(both)
}

impl View {
    fn new(shot: Shot, options: Options, done: Done) -> Option<Self> {
        let scale = shot.display.scale;
        let (width, height) = shot.pixels();
        let (width, height) = (width as i32, height as i32);

        let font = Font::new(LETTERS, LABEL_FONT_SIZE * scale, 400);
        let mut words = String::from(match options.then {
            Then::Record => "To record, drag, or click a window        Alt  part of it",
            Then::Text => "To copy text, drag, or click a window        Alt  part of it",
            Then::Color => {
                "Click to copy the color        ← ↑ ↓ →  by one pixel        Esc  cancel"
            }
            Then::Measure => {
                "Click to copy the size, or drag over something        ← ↑ ↓ →  by one pixel        Esc  cancel"
            }
            _ => "Drag, or click a window        Alt  part of it",
        });
        let is_picking = options.then.looks_at_pixels();
        if !is_picking && options.last.is_some() {
            words.push_str("        R  last area");
        }
        if !is_picking {
            words.push_str(
                "        C  copy color        W  windows        M  magnifier        Esc  cancel",
            );
        }
        let long = f64::from(font.measure(&words).0) + 24.0 * scale;
        let high = LABEL_HEIGHT * scale;
        let hint = rect(PointRect {
            x: (f64::from(width) - long) / 2.0,
            y: f64::from(height) - high - 28.0 * scale,
            width: long,
            height: high,
        });
        Some(Self {
            window: Cell::default(),
            pixels: shot.pixels(),
            dimmed: Canvas::new(width, height)?.into(),
            back: Canvas::new(width, height)?.into(),
            shot,
            options,
            highlights: Cell::new(options.highlight_windows && !is_picking),
            magnifies: Cell::new(options.magnifier || is_picking),
            scale,
            press: Cell::new(Press::Up),
            pointer: Cell::new((-1.0, -1.0)),
            holds_space: Cell::default(),
            selection: Cell::default(),
            room: Cell::default(),
            parts: RefCell::default(),
            button_font: Font::new(LETTERS, 13.0 * scale, 600),
            sign_font: Font::new(SIGNS, 16.0 * scale, 400),
            font,
            hint: (hint, words),
            label: RefCell::default(),
            window_mark: Cell::default(),
            magnifier: Cell::default(),
            bar: Cell::default(),
            bar_size: Cell::default(),
            buttons: RefCell::default(),
            hovered: Cell::default(),
            done,
        })
    }

    /// Waits for the picture, and uses the time.
    fn get_picture(&self) -> Result<(), String> {
        let mut dimmed = self.dimmed.borrow_mut();
        dimmed.warm_up();
        self.back.borrow_mut().warm_up();
        self.shot.finish()?;
        timing::mark("picture");
        if self.is_picking() {
            // Pixels are shown as they are.
            let all = whole_rect(PixelRect::whole(self.pixels));
            self.shot.picture().copy_to(dimmed.dc, all, (0, 0));
        } else {
            dimmed.dim(self.shot.picture(), DIMMED);
        }
        Ok(())
    }

    /// Sizes as for a display at 100%, in pixels.
    fn px(&self, size: f64) -> i32 {
        (size * self.scale).round() as i32
    }

    fn size(&self) -> (f64, f64) {
        (self.pixels.0.into(), self.pixels.1.into())
    }

    fn add_buttons(&self) {
        let (gap, side) = (self.px(6.0), self.px(32.0));
        let window = self.window.get();
        let mut x = gap;
        // SAFETY: the parent is valid. It owns the buttons and the tooltips, and ends them.
        unsafe {
            let tips = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                None,
                WS_POPUP | WINDOW_STYLE(0x01), // also while the window is not in front
                0,
                0,
                0,
                0,
                Some(window),
                None,
                Some(instance()),
                None,
            );
            for (at, (title, _, keys, _)) in BUTTONS.iter().enumerate() {
                let options = &self.options;
                if *title == "Record" && !options.can_record
                    || *title == "Scroll" && !options.can_scroll
                {
                    continue;
                }
                let width = if self.options.icon_buttons {
                    side
                } else {
                    self.button_font.measure(title).0 + self.px(28.0)
                };
                let name = wide(title);
                let button = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("BUTTON"),
                    PCWSTR(name.as_ptr()),
                    WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                    0,
                    0,
                    width,
                    side,
                    Some(window),
                    Some(HMENU((FIRST_BUTTON + at) as *mut _)),
                    Some(instance()),
                    None,
                );
                let Ok(button) = button else { continue };
                x += width + gap;
                let _ = SetWindowSubclass(button, Some(on_button_message), 1, 0);
                self.buttons.borrow_mut().push(button);
                // An icon alone needs its name in the tooltip.
                let help = wide(match self.options.icon_buttons {
                    true => format!("{title}  {keys}"),
                    false => (*keys).to_owned(),
                });
                if let Ok(tips) = tips {
                    let tool = TTTOOLINFOW {
                        cbSize: size_of::<TTTOOLINFOW>() as u32,
                        uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                        hwnd: window,
                        uId: button.0 as usize,
                        lpszText: windows::core::PWSTR(help.as_ptr().cast_mut()),
                        ..Default::default()
                    };
                    let tool = LPARAM(&raw const tool as isize);
                    SendMessageW(tips, TTM_ADDTOOLW, None, Some(tool));
                }
            }
        }
        self.bar_size.set((x, side + 2 * gap));
    }

    fn finish(&self, outcome: Outcome) {
        (self.done)(main_thread(), outcome);
    }

    /// Whether a click is about the pixel under the pointer, not about a window.
    fn is_picking(&self) -> bool {
        self.options.then.looks_at_pixels()
    }

    /// Copies the color under the pointer, or the size of what is there.
    fn pick(&self) {
        if self.options.then == Then::Measure {
            return self
                .measured()
                .map_or((), |area| self.finish(Outcome::Measure(area)));
        }
        if let Some((color, _)) = self.color_at(self.pointer.get()) {
            self.finish(Outcome::Color(color));
        }
    }

    /// The size of an area as it is shown.
    fn size_of(&self, area: PixelRect) -> String {
        match self.options.then {
            Then::Measure => size_text(area, self.options.ruler_scale),
            _ => area.label(),
        }
    }

    /// What the user drags over, or else the room around the pointer.
    fn measured(&self) -> Option<PixelRect> {
        let room = self.room.get().map(|(room, _)| room);
        self.selection.get().or(room)
    }

    /// Something is selected. A shortcut may already say what to do with it.
    fn selected(&self) {
        self.finish_with(match self.options.then {
            Then::Choose => |_| Outcome::Selected,
            Then::Copy => Outcome::Copy,
            Then::Save => Outcome::Save,
            Then::Both => Outcome::CopyAndSave,
            Then::Record => Outcome::Record,
            Then::Text => Outcome::Text,
            Then::Measure => Outcome::Measure,
            // Then nothing can be selected.
            Then::Color => return,
        });
    }

    /// Does nothing while nothing is selected.
    fn finish_with(&self, outcome: fn(PixelRect) -> Outcome) {
        let Some(area) = self.selection.get() else {
            return;
        };
        let outcome = outcome(area);
        // The keys belong to different tools, too.
        let is_possible = match (outcome, self.options.then) {
            (Outcome::Text(_), then) => then == Then::Text,
            (Outcome::Measure(_), then) => then == Then::Measure,
            (_, Then::Text | Then::Measure) => false,
            (Outcome::Record(_), _) => self.options.can_record,
            (Outcome::Scroll(_), then) => self.options.can_scroll && then != Then::Record,
            (_, then) => then != Then::Record,
        };
        if is_possible {
            self.finish(outcome);
        }
    }

    /// Everything there has to be drawn again.
    fn changed(&self, area: RECT) {
        // SAFETY: the window is valid.
        let _ = unsafe { InvalidateRect(Some(self.window.get()), Some(&area), false) };
    }

    // The mouse

    fn mouse_down(&self, at: (f64, f64)) {
        self.press.set(Press::Click(at));
        // SAFETY: the window is valid. The mouse keeps talking to it outside too.
        unsafe {
            SetCapture(self.window.get());
            let _ = SetFocus(Some(self.window.get()));
        }
    }

    /// With the button down.
    fn mouse_dragged(&self, end: (f64, f64)) {
        if self.options.then == Then::Color {
            return self.point_at(end);
        }
        let start = match self.press.get() {
            Press::Up => return,
            Press::Click(start)
                if (end.0 - start.0).hypot(end.1 - start.1) < DRAG_START * self.scale =>
            {
                return;
            }
            Press::Drag(start) if self.holds_space.get() => {
                let before = self.pointer.get();
                (start.0 + end.0 - before.0, start.1 + end.1 - before.1)
            }
            Press::Click(start) | Press::Drag(start) => start,
        };
        self.press.set(Press::Drag(start));
        // The pixels under both ends belong to the selection.
        let low = (start.0.min(end.0), start.1.min(end.1));
        let high = (start.0.max(end.0) + 1.0, start.1.max(end.1) + 1.0);
        self.select(selection::from_drag(low, high, 1.0, self.pixels));
        self.point_at(end);
    }

    fn mouse_up(&self, at: (f64, f64)) {
        let press = self.press.replace(Press::Up);
        if self.is_picking() {
            if !matches!(press, Press::Up) {
                // SAFETY: no arguments. `press` is up already.
                let _ = unsafe { ReleaseCapture() };
                if matches!(press, Press::Drag(_)) {
                    return self.selected();
                }
                self.point_at(at);
                self.pick();
            }
            return;
        }
        match press {
            Press::Click(at) => {
                // A click on a window takes the window, a click on the desktop everything.
                let window = self.part_at(at).or_else(|| {
                    let window = selection::topmost(&self.shot.windows, at)?;
                    PixelRect::from_points(window, 1.0, self.pixels)
                });
                self.select(Some(
                    window.unwrap_or_else(|| PixelRect::whole(self.pixels)),
                ));
            }
            // The buttons appear once the drag is over.
            Press::Drag(_) => self.select(self.selection.get()),
            Press::Up => return,
        }
        // SAFETY: no arguments. `press` is up already, so the message about this does nothing.
        let _ = unsafe { ReleaseCapture() };
        self.point_at(at);
        self.selected();
    }

    /// Something else took the mouse, for example a system window.
    fn mouse_lost(&self) {
        if !matches!(self.press.replace(Press::Up), Press::Up) {
            // The ruler starts again.
            let area = self.selection.get().filter(|_| !self.is_picking());
            self.select(area);
        }
    }

    // The keyboard

    /// Returns false for a key that means nothing here.
    fn key_down(&self, key: VIRTUAL_KEY) -> bool {
        // SAFETY: plain values.
        let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
        let (control, option) = (held(VK_CONTROL), held(VK_MENU));
        let step = if held(VK_SHIFT) { 10 } else { 1 };
        match key {
            VK_ESCAPE => self.finish(Outcome::Cancel),
            VK_RETURN | VK_SPACE if self.is_picking() => self.pick(),
            VK_RETURN => self.finish_with(Outcome::Copy),
            VK_LEFT => self.arrow(-step, 0, option),
            VK_RIGHT => self.arrow(step, 0, option),
            VK_UP => self.arrow(0, -step, option),
            VK_DOWN => self.arrow(0, step, option),
            VK_SPACE => self.holds_space.set(true),
            VK_TAB => self.next_button(held(VK_SHIFT)),
            VK_MENU => self.want_parts(true),
            _ if option => return false,
            _ if control && self.is_picking() => return false,
            _ if control => return self.command(key),
            _ => return self.letter(key),
        }
        true
    }

    fn key_up(&self, key: VIRTUAL_KEY) {
        match key {
            VK_SPACE => self.holds_space.set(false),
            VK_MENU => self.want_parts(false),
            _ => {}
        }
    }

    fn want_parts(&self, is_on: bool) {
        let is_on = is_on && !self.is_picking();
        let was_on = std::mem::replace(&mut self.parts.borrow_mut().is_on, is_on);
        if was_on != is_on {
            self.point_at(self.pointer.get());
        }
    }

    /// Keys held together with Ctrl.
    fn command(&self, key: VIRTUAL_KEY) -> bool {
        match key.0 as u8 {
            b'A' => {
                self.select(Some(PixelRect::whole(self.pixels)));
                self.point_at((-1.0, -1.0));
                self.selected();
            }
            b'C' => self.finish_with(Outcome::Copy),
            b'S' => self.finish_with(Outcome::Save),
            b'E' => self.finish_with(Outcome::Edit),
            b'P' => self.finish_with(Outcome::Pin),
            b'L' => self.finish_with(Outcome::Scroll),
            b'R' => self.finish_with(Outcome::Record),
            _ => return false,
        }
        true
    }

    fn letter(&self, key: VIRTUAL_KEY) -> bool {
        if !matches!(self.press.get(), Press::Up) {
            return false;
        }
        match key.0 as u8 {
            b'C' => self.pick(),
            _ if self.is_picking() => return false,
            b'R' => {
                if let Some(last) = self.options.last {
                    self.select(Some(last));
                    self.point_at(self.pointer.get());
                    self.selected();
                }
            }
            b'W' => self.switch(Switch::HighlightWindows, &self.highlights),
            b'M' => self.switch(Switch::Magnifier, &self.magnifies),
            _ => return false,
        }
        true
    }

    fn switch(&self, which: Switch, now: &Cell<bool>) {
        now.set(!now.get());
        self.point_at(self.pointer.get());
        self.finish(Outcome::Switched(which, now.get()));
    }

    /// Moves the selection by 1 pixel, or 10 with Shift. With Alt, changes its size. While a color is
    /// picked, moves the pixel that is looked at.
    fn arrow(&self, x: i32, y: i32, resize: bool) {
        if self.is_picking() {
            let by = (x.into(), y.into());
            return self.point_at(selection::nudged(self.pointer.get(), by, self.size(), 1.0));
        }
        if let Some(area) = self.selection.get() {
            self.select(Some(if resize {
                area.resized(x, y, self.pixels)
            } else {
                area.moved(x, y, self.pixels)
            }));
        }
    }

    fn next_button(&self, back: bool) {
        if self.bar.get().is_none() {
            return;
        }
        // SAFETY: both windows are valid.
        unsafe {
            let window = self.window.get();
            let now = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
            let now = (now != window).then_some(now);
            if let Ok(next) = GetNextDlgTabItem(window, now, back) {
                let _ = SetFocus(Some(next));
            }
        }
    }

    // What is selected and what shows

    fn select(&self, area: Option<PixelRect>) {
        let line = self.px(1.0).max(1);
        // The border sits outside the selection so it hides none of it.
        let with_border = |area: PixelRect| grown(whole_rect(area), line);
        let before = self.selection.replace(area);
        for area in [before, area].into_iter().flatten() {
            self.changed(with_border(area));
        }
        if before.is_none() != area.is_none() {
            self.changed(self.hint.0);
        }
        let label = area.map(|area| {
            let text = self.size_of(area);
            let size = (
                f64::from(self.font.measure(&text).0) + 12.0 * self.scale,
                LABEL_HEIGHT * self.scale,
            );
            let (x, y) = selection::label_origin(area.to_points(1.0), size, self.size());
            let place = PointRect {
                x: x.round(),
                y: y.round(),
                width: size.0.round(),
                height: size.1.round(),
            };
            (rect(place), text)
        });
        let old = self.label.replace(label.clone());
        for (place, _) in [old, label].into_iter().flatten() {
            self.changed(place);
        }
        let choosing = area.is_none() || matches!(self.press.get(), Press::Drag(_));
        self.place_buttons(area.filter(|_| !choosing));
    }

    /// Next to the area, or nowhere.
    fn place_buttons(&self, area: Option<PixelRect>) {
        let (width, height) = self.bar_size.get();
        let bar = area.map(|area| {
            let size = (f64::from(width), f64::from(height));
            let above = (LABEL_HEIGHT + LABEL_GAP) * self.scale;
            let points = area.to_points(1.0);
            let (x, y) = selection::buttons_origin(points, size, above, self.size());
            rect(PointRect {
                x: x.round(),
                y: y.round(),
                width: size.0,
                height: size.1,
            })
        });
        let before = self.bar.replace(bar);
        if before == bar {
            return;
        }
        for place in [before, bar].into_iter().flatten() {
            self.changed(place);
        }
        let gap = self.px(6.0);
        let buttons = self.buttons.borrow().clone();
        let mut x = bar.map_or(0, |bar| bar.left + gap);
        for button in buttons {
            // SAFETY: the buttons live as long as the window.
            unsafe {
                if let Some(bar) = bar {
                    let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(button, None, x, bar.top + gap, 0, 0, how);
                    let mut size = RECT::default();
                    let _ =
                        windows::Win32::UI::WindowsAndMessaging::GetClientRect(button, &mut size);
                    x += size.right + gap;
                }
                let _ = ShowWindow(button, if bar.is_some() { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if bar.is_none() {
            // A hidden button must not keep the keyboard.
            // SAFETY: the window is valid.
            let _ = unsafe { SetFocus(Some(self.window.get())) };
        }
    }

    /// Shows the window and the pixels under the pointer.
    fn point_at(&self, at: (f64, f64)) {
        self.pointer.set(at);
        let size = self.size();
        let on_screen = (0.0..size.0).contains(&at.0) && (0.0..size.1).contains(&at.1);
        let dragging = matches!(self.press.get(), Press::Drag(_));
        let choosing = self.selection.get().is_none() || dragging;

        let part = (on_screen && choosing && !dragging).then(|| self.part_at(at));
        let window = (self.highlights.get() && on_screen && choosing && !dragging)
            .then(|| selection::topmost(&self.shot.windows, at))
            .flatten()
            .and_then(|window| PixelRect::from_points(window, 1.0, self.pixels));
        let mark = part.flatten().or(window).map(whole_rect);
        let old = self.window_mark.replace(mark);
        if old != mark {
            for place in [old, mark].into_iter().flatten() {
                self.changed(place);
            }
        }

        let measures = self.options.then == Then::Measure && on_screen && !dragging;
        let room = measures.then(|| self.room_at(at)).flatten();
        let old = self.room.replace(room);
        if old != room {
            for (_, lines) in [old, room].into_iter().flatten() {
                for line in lines {
                    self.changed(whole_rect(line));
                }
            }
        }

        let magnify = self.magnifies.get() && on_screen && choosing;
        let magnifier = magnify.then(|| self.color_at(at)).flatten();
        let magnifier = magnifier.map(|(color, (x, y))| {
            let side = self.magnifier_side();
            let size = (f64::from(side), f64::from(side + self.px(LABEL_HEIGHT)));
            let (left, top) = selection::magnifier_origin(at, size, self.size());
            let place = rect(PointRect {
                x: left.round(),
                y: top.round(),
                width: size.0,
                height: size.1,
            });
            (place, (x as i32, y as i32), color)
        });
        let old = self.magnifier.replace(magnifier);
        if old != magnifier {
            for (place, ..) in [old, magnifier].into_iter().flatten() {
                self.changed(place);
            }
        }
    }

    fn zoom(&self) -> i32 {
        self.px(MAGNIFIER_ZOOM)
    }

    fn magnifier_side(&self) -> i32 {
        MAGNIFIER_PIXELS * self.zoom()
    }

    /// The color under a point of the screen, and which pixel that is.
    fn color_at(&self, at: (f64, f64)) -> Option<(Color, (u32, u32))> {
        let pixel = |at: f64, side: u32| {
            let at = at.floor();
            (0.0..f64::from(side)).contains(&at).then_some(at as u32)
        };
        let (x, y) = (pixel(at.0, self.pixels.0)?, pixel(at.1, self.pixels.1)?);
        let one = PixelRect {
            x,
            y,
            width: 1,
            height: 1,
        };
        let picture = self.shot.part(one).ok()?;
        let [r, g, b, _] = picture.rgba().first_chunk().copied()?;
        Some(([r, g, b], (x, y)))
    }

    /// The part of a window that a click would take, if Alt is down.
    fn part_at(&self, at: (f64, f64)) -> Option<PixelRect> {
        const LEAST: f64 = 24.0;
        let mut parts = self.parts.borrow_mut();
        if !parts.is_on {
            return None;
        }
        let window = selection::topmost(&self.shot.windows, at)?;
        let window = PixelRect::from_points(window, 1.0, self.pixels)?;
        if parts.window.as_ref().is_none_or(|(old, _)| *old != window) {
            parts.window = Some((window, self.shot.part(window).ok()?));
            parts.found.clear();
        }
        let pixel = (at.0 as u32, at.1 as u32);
        // Nothing can be new inside the smallest part.
        if parts.found.last().is_none_or(|part| !part.has(pixel)) {
            let picture = &parts.window.as_ref()?.1;
            let inside = (
                pixel.0.saturating_sub(window.x),
                pixel.1.saturating_sub(window.y),
            );
            let found = parts_at(picture, inside, (LEAST * self.scale) as u32);
            parts.found = found
                .into_iter()
                .map(|part| PixelRect {
                    x: window.x + part.left as u32,
                    y: window.y + part.top as u32,
                    width: part.width(),
                    height: part.height(),
                })
                .collect();
            parts.larger = 0;
        }
        let at = parts.found.len().checked_sub(1 + parts.larger)?;
        parts.found.get(at).copied()
    }

    /// Up for a larger part, and in the end the whole window. Down for a smaller one.
    fn scroll_parts(&self, steps: f64) {
        let mut parts = self.parts.borrow_mut();
        if !parts.is_on {
            return;
        }
        parts.scrolled += steps;
        let whole = parts.scrolled.trunc();
        parts.scrolled -= whole;
        let larger = parts.larger.saturating_add_signed(whole as isize);
        parts.larger = larger.min(parts.found.len());
        drop(parts);
        if whole != 0.0 {
            self.point_at(self.pointer.get());
        }
    }

    // Drawing

    fn paint(&self) {
        let mut info = PAINTSTRUCT::default();
        // SAFETY: both calls belong together.
        unsafe {
            let dc = BeginPaint(self.window.get(), &mut info);
            self.draw(info.rcPaint);
            self.back
                .borrow()
                .copy_to(dc, info.rcPaint, (info.rcPaint.left, info.rcPaint.top));
            let _ = EndPaint(self.window.get(), &info);
        }
    }

    fn draw(&self, part: RECT) {
        let dc = self.back.borrow().dc;
        self.dimmed
            .borrow()
            .copy_to(dc, part, (part.left, part.top));
        if let Some(area) = self.selection.get() {
            let area = whole_rect(area);
            if let Some(clear) = common(area, part) {
                self.shot
                    .picture()
                    .copy_to(dc, clear, (clear.left, clear.top));
            }
            let line = self.px(1.0).max(1);
            // White could not be seen on a screen that is not darker.
            let color = match self.options.then {
                Then::Measure => RED,
                _ => WHITE,
            };
            paint::frame(dc, grown(area, line), line, color);
        }
        if let Some((_, lines)) = self.room.get() {
            for line in lines {
                paint::fill(dc, whole_rect(line), RED);
            }
        }
        if let Some(mark) = self.window_mark.get() {
            if let Some(seen) = common(mark, part) {
                self.back.borrow_mut().tint(seen, ACCENT, 0.22);
            }
            paint::frame(dc, mark, self.px(2.0), ACCENT);
        }
        if let Some((place, text)) = &*self.label.borrow() {
            self.draw_text(*place, text, 4.0, part);
        }
        if self.selection.get().is_none() {
            self.draw_text(self.hint.0, &self.hint.1, 6.0, part);
        }
        if let Some((place, pixel, color)) = self.magnifier.get()
            && common(place, part).is_some()
        {
            self.draw_magnifier(place, pixel, color);
        }
        if let Some(bar) = self.bar.get()
            && common(bar, part).is_some()
        {
            let look = Shape {
                corner: (12.0 * self.scale) as f32,
                fill: (RAISED, 1.0),
                line: Some((self.scale as f32, CONTROL)),
            };
            if let Some(shape) = paint::shape(bar.right - bar.left, bar.bottom - bar.top, look) {
                shape.lay_over(dc, (bar.left, bar.top));
            }
        }
    }

    fn draw_text(&self, place: RECT, text: &str, corner: f64, part: RECT) {
        if common(place, part).is_none() {
            return;
        }
        let look = Shape {
            corner: (corner * self.scale) as f32,
            fill: ([0; 3], 0.75),
            line: None,
        };
        let size = (place.right - place.left, place.bottom - place.top);
        if let Some(shape) = paint::shape(size.0, size.1, look) {
            shape.lay_over(self.back.borrow().dc, (place.left, place.top));
        }
        self.font.write(self.back.borrow().dc, place, text, WHITE);
    }

    /// The room around a point, and the lines that show it.
    fn room_at(&self, at: (f64, f64)) -> Option<Room> {
        let pixel = (at.0 as u32, at.1 as u32);
        let room = ruler::room_at(pixel, self.pixels, |area| self.shot.part(area).ok())?;
        let lines = ruler::lines(room, pixel, self.scale, self.pixels);
        Some((room, lines))
    }

    fn draw_magnifier(&self, place: RECT, (x, y): (i32, i32), color: Color) {
        let dc = self.back.borrow().dc;
        let (zoom, side) = (self.zoom(), self.magnifier_side());
        paint::fill(dc, place, [0; 3]);
        // Only the pixels that exist. At the edges of the screen, the rest stays black.
        let half = MAGNIFIER_PIXELS / 2;
        let (left, top) = ((x - half).max(0), (y - half).max(0));
        let right = (x + half + 1).min(self.shot.picture().width);
        let bottom = (y + half + 1).min(self.shot.picture().height);
        // SAFETY: both pictures are valid, and the part lies inside.
        unsafe {
            SetStretchBltMode(dc, COLORONCOLOR);
            let _ = StretchBlt(
                dc,
                place.left + (left - (x - half)) * zoom,
                place.top + (top - (y - half)) * zoom,
                (right - left) * zoom,
                (bottom - top) * zoom,
                Some(self.shot.picture().dc),
                left,
                top,
                right - left,
                bottom - top,
                SRCCOPY,
            );
        }
        let line = self.px(1.0).max(1);
        let middle = RECT {
            left: place.left + half * zoom,
            top: place.top + half * zoom,
            right: place.left + (half + 1) * zoom,
            bottom: place.top + (half + 1) * zoom,
        };
        paint::frame(dc, grown(middle, line), line, RED);
        let words = RECT {
            top: place.top + side,
            ..place
        };
        let measured = (self.options.then == Then::Measure)
            .then(|| self.measured())
            .flatten();
        let text = match measured {
            Some(area) => self.size_of(area),
            None => self.options.colors.write_short(color),
        };
        self.font.write(dc, words, &text, WHITE);
        paint::frame(dc, place, line, WHITE);
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let Some((title, sign, ..)) = (item.CtlID as usize)
            .checked_sub(FIRST_BUTTON)
            .and_then(|at| BUTTONS.get(at))
        else {
            return;
        };
        let area = item.rcItem;
        let has = |state: u32| item.itemState.0 & state != 0;
        let is_main = *title == "Copy";
        let is_hovered = self.hovered.get() == item.hwndItem || has(ODS_SELECTED.0);
        let fill = match (is_main, is_hovered) {
            (true, false) => ACCENT,
            (true, true) => [0x2e, 0x65, 0xcf],
            (false, true) => HOVER,
            (false, false) if self.options.icon_buttons => RAISED,
            (false, false) => CONTROL,
        };
        let ring = if is_main { TEXT } else { FOCUS };
        let look = Shape {
            corner: (8.0 * self.scale) as f32,
            fill: (fill, 1.0),
            line: has(ODS_FOCUS.0).then_some(((2.0 * self.scale) as f32, ring)),
        };
        paint::fill(item.hDC, area, RAISED);
        if let Some(shape) = paint::shape(area.right, area.bottom, look) {
            shape.lay_over(item.hDC, (0, 0));
        }
        if self.options.icon_buttons {
            self.sign_font.write(item.hDC, area, sign, TEXT);
        } else {
            self.button_font.write(item.hDC, area, title, TEXT);
        }
    }

    fn hover(&self, button: HWND, on: bool) {
        let before = self
            .hovered
            .replace(if on { button } else { HWND::default() });
        for button in [before, button] {
            if !button.0.is_null() {
                // SAFETY: Windows checks the handle.
                let _ = unsafe { InvalidateRect(Some(button), None, false) };
            }
        }
    }
}

/// The data of a capture window. Another `Rc` keeps it until the message is done, even if the
/// window is closed meanwhile.
fn view_of(window: HWND) -> Option<Rc<View>> {
    // SAFETY: the number is null or the data of the living window, see `CaptureScreen`.
    unsafe {
        let view = GetWindowLongPtrW(window, GWLP_USERDATA) as *const View;
        (!view.is_null()).then(|| {
            Rc::increment_strong_count(view);
            Rc::from_raw(view)
        })
    }
}

extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: Windows passes on what `CreateWindowExW` got.
        unsafe {
            let made = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, made.lpCreateParams as isize);
        }
    }
    if let Some(view) = view_of(window) {
        let (x, y) = events::point(lparam.0);
        let at = (f64::from(x), f64::from(y));
        let key = VIRTUAL_KEY(wparam.0 as u16);
        match message {
            WM_PAINT => {
                view.paint();
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DRAWITEM => {
                // SAFETY: Windows passes a valid description.
                view.draw_button(unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) });
                return LRESULT(1);
            }
            WM_COMMAND => {
                let at = (wparam.0 & 0xffff).checked_sub(FIRST_BUTTON);
                if let Some((.., press)) = at.and_then(|at| BUTTONS.get(at)) {
                    press(&view);
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => view.mouse_down(at),
            WM_LBUTTONUP => view.mouse_up(at),
            WM_MOUSEMOVE => {
                if matches!(view.press.get(), Press::Up) {
                    view.point_at(at);
                } else {
                    view.mouse_dragged(at);
                }
            }
            WM_RBUTTONDOWN => view.finish(Outcome::Cancel),
            WM_CAPTURECHANGED => view.mouse_lost(),
            WM_MOUSEWHEEL => {
                let mut point = POINT { x, y };
                // SAFETY: Windows changes one point.
                let _ = unsafe { ScreenToClient(window, &mut point) };
                let steps = f64::from((wparam.0 >> 16) as u16 as i16) / 120.0;
                view.scroll_parts(steps);
                return LRESULT(0);
            }
            // Alt alone would open a menu that is not there, and Alt+F4 is as good as Esc.
            WM_SYSKEYDOWN if key.0 == 0x73 => view.finish(Outcome::Cancel),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                view.key_down(key);
                return LRESULT(0);
            }
            WM_KEYUP | WM_SYSKEYUP => {
                view.key_up(key);
                return LRESULT(0);
            }
            WM_SYSCHAR => return LRESULT(0),
            // The picture does not fit the screen any more.
            WM_DISPLAYCHANGE => view.finish(Outcome::Cancel),
            _ => {}
        }
        if message == WM_SYSKEYDOWN {
            return LRESULT(0);
        }
    }
    // SAFETY: passes on exactly what arrived.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Buttons keep Space and Enter for themselves. All other keys work as if none had the keyboard.
unsafe extern "system" fn on_button_message(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{BM_CLICK, GetParent};
    // SAFETY: the button is valid during its messages, and so is its parent.
    unsafe {
        let parent = GetParent(button).unwrap_or_default();
        let key = VIRTUAL_KEY(wparam.0 as u16);
        match message {
            WM_KEYDOWN if key == VK_RETURN => {
                SendMessageW(button, BM_CLICK, None, None);
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP if key != VK_SPACE => {
                return SendMessageW(parent, message, Some(wparam), Some(lparam));
            }
            WM_MOUSEMOVE => {
                if let Some(view) = view_of(parent)
                    && view.hovered.get() != button
                {
                    view.hover(button, true);
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: button,
                        dwHoverTime: 0,
                    });
                }
            }
            WM_MOUSELEAVE => {
                if let Some(view) = view_of(parent) {
                    view.hover(button, false);
                }
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(button, Some(on_button_message), id);
            }
            _ => {}
        }
        DefSubclassProc(button, message, wparam, lparam)
    }
}
