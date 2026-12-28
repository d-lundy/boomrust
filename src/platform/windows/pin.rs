//! A picture that stays on top of all windows.
//!
//! It lives in the taskbar process. A window of its own process would need far more memory than
//! the picture itself.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute},
            Gdi::{
                BeginPaint, EndPaint, HALFTONE, InvalidateRect, PAINTSTRUCT, SRCCOPY,
                ScreenToClient, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
            },
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VK_CONTROL, VK_ESCAPE,
            },
            WindowsAndMessaging::{
                AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
                DestroyMenu, DestroyWindow, GWLP_USERDATA, GetClientRect, GetWindowLongPtrW,
                GetWindowRect, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MF_SEPARATOR, MF_STRING,
                SW_SHOWNA, SWP_NOACTIVATE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
                ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu, WM_CAPTURECHANGED,
                WM_CLOSE, WM_CONTEXTMENU, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSW,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{
    MainThread,
    capture::{self, from_rect},
    events::{self, instance, register_class},
    paint::{self, Canvas, Font, SIGNS, Shape},
};
use crate::core::{design, picture::Picture, selection::PointRect};

/// No side gets shorter than this, so the picture can always be found and moved.
const LEAST: f64 = 48.0;
/// How many times its own size a picture can have.
const MOST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Copy,
    Save,
    Edit,
    Close,
}

/// Called with the number of the pin. The pin may be dropped only after this has returned.
type Done = fn(u32, Wish);

/// Disappears when dropped.
pub struct Pin {
    pub number: u32,
    window: HWND,
    view: Rc<View>,
}

struct View {
    number: u32,
    picture: Canvas,
    /// The picture on white, if one can see through it.
    shown: Option<Canvas>,
    /// How large it was when it was pinned.
    natural: (f64, f64),
    done: Done,
    /// Whether the pointer is over it, and over its button.
    hover: Cell<(bool, bool)>,
    /// Where it was taken with the mouse, from its top left.
    held: Cell<Option<(i32, i32)>>,
    /// The exact place. The window has whole pixels only, and would drift.
    frame: Cell<PointRect>,
    sign: RefCell<Option<(f64, Font)>>,
}

const CLASS: PCWSTR = w!("boomrust.pin");

impl Pin {
    /// Shows `picture` at `frame`, a place on the screen.
    pub fn new(
        _: MainThread,
        number: u32,
        picture: Picture,
        frame: PointRect,
        done: Done,
    ) -> Result<Self, String> {
        let failed = || "Windows could not show the picture.".to_string();
        let canvas = Canvas::of(&picture).ok_or_else(failed)?;
        let is_solid = picture.rgba().iter().skip(3).step_by(4).all(|a| *a == 255);
        drop(picture);
        let shown = if is_solid {
            None
        } else {
            let mut shown = Canvas::new(canvas.width, canvas.height).ok_or_else(failed)?;
            let from = canvas.read().as_chunks::<4>().0;
            for (to, from) in shown.bytes().as_chunks_mut::<4>().0.iter_mut().zip(from) {
                let a = u32::from(from[3]);
                *to = from.map(|c| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8);
            }
            Some(shown)
        };
        let view = Rc::new(View {
            number,
            picture: canvas,
            shown,
            natural: (frame.width, frame.height),
            done,
            hover: Cell::default(),
            held: Cell::default(),
            frame: Cell::new(frame),
            sign: RefCell::default(),
        });
        // SAFETY: the class has a procedure for exactly this data, which `Drop` takes back.
        unsafe {
            register_class(&WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(on_message),
                hInstance: instance(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            let (x, y, width, height) = whole(frame);
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS,
                w!("Pinned picture"),
                WS_POPUP,
                x,
                y,
                width,
                height,
                None,
                None,
                Some(instance()),
                None,
            )
            .map_err(|_| failed())?;
            // Windows 10 has only square ones.
            let corner = DWMWCP_ROUNDSMALL;
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner).cast(),
                4,
            );
            SetWindowLongPtrW(window, GWLP_USERDATA, Rc::as_ptr(&view) as isize);
            // The program the user works in stays in front.
            let _ = ShowWindow(window, SW_SHOWNA);
            Ok(Self {
                number,
                window,
                view,
            })
        }
    }

    pub fn picture(&self) -> Result<Picture, String> {
        let picture = &self.view.picture;
        let rgba = picture.read().as_chunks::<4>().0;
        let rgba = rgba.iter().flat_map(|[b, g, r, a]| [*r, *g, *b, *a]);
        Picture::new(picture.width as u32, picture.height as u32, rgba.collect())
    }

    pub fn frame(&self) -> PointRect {
        window_frame(self.window)
    }

    /// For tests.
    pub fn window(&self) -> HWND {
        self.window
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        // SAFETY: made on this thread. The window must not see the data after this.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
        }
    }
}

fn window_frame(window: HWND) -> PointRect {
    let mut rect = RECT::default();
    // SAFETY: Windows writes one rectangle.
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    from_rect(rect)
}

fn whole(frame: PointRect) -> (i32, i32, i32, i32) {
    let side = |side: f64| side.round().max(1.0) as i32;
    (
        frame.x.round() as i32,
        frame.y.round() as i32,
        side(frame.width),
        side(frame.height),
    )
}

/// A place in the middle of the screen for a picture, which is made smaller if it has to.
pub fn in_middle(screen: PointRect, (width, height): (u32, u32)) -> PointRect {
    const ROOM: f64 = 0.7;
    let (width, height) = (f64::from(width), f64::from(height));
    let shrink = (screen.width * ROOM / width)
        .min(screen.height * ROOM / height)
        .min(1.0);
    let (width, height) = ((width * shrink).max(1.0), (height * shrink).max(1.0));
    PointRect {
        x: (screen.x + (screen.width - width) / 2.0).round(),
        y: (screen.y + (screen.height - height) / 2.0).round(),
        width,
        height,
    }
}

/// The frame made larger or smaller around `at`, which is a part of its size.
fn resized(
    frame: PointRect,
    natural: (f64, f64),
    least: f64,
    factor: f64,
    at: (f64, f64),
) -> PointRect {
    let least = least / natural.0.min(natural.1).max(1.0);
    let now = frame.width / natural.0.max(1.0);
    // A picture that is small already may stay as it is.
    let scale = (now * factor).clamp(least.min(1.0), MOST);
    let (width, height) = (natural.0 * scale, natural.1 * scale);
    PointRect {
        x: frame.x + (frame.width - width) * at.0,
        y: frame.y + (frame.height - height) * at.1,
        width,
        height,
    }
}

impl View {
    fn finish(&self, wish: Wish) {
        (self.done)(self.number, wish);
    }

    fn scale(&self) -> f64 {
        capture::display_with(self.frame.get()).scale
    }

    /// In the top right corner, where Windows has it too.
    fn close_button(&self, window: HWND) -> RECT {
        let scale = self.scale();
        let (gap, side) = ((6.0 * scale) as i32, (28.0 * scale) as i32);
        let right = client(window).right - gap;
        RECT {
            left: right - side,
            top: gap,
            right,
            bottom: gap + side,
        }
    }

    fn set_hover(&self, window: HWND, hover: (bool, bool)) {
        if self.hover.replace(hover) != hover {
            // SAFETY: the window is valid. Only the button changes.
            let _ =
                unsafe { InvalidateRect(Some(window), Some(&self.close_button(window)), false) };
        }
    }

    fn paint(&self, window: HWND) {
        let area = client(window);
        let mut info = PAINTSTRUCT::default();
        // SAFETY: both calls belong together, and the back picture lives between them.
        unsafe {
            let dc = BeginPaint(window, &mut info);
            let part = info.rcPaint;
            let shown = self.shown.as_ref().unwrap_or(&self.picture);
            if let Some(back) = Canvas::new(part.right - part.left, part.bottom - part.top) {
                SetStretchBltMode(back.dc, HALFTONE);
                let _ = SetBrushOrgEx(back.dc, 0, 0, None);
                let _ = StretchBlt(
                    back.dc,
                    -part.left,
                    -part.top,
                    area.right,
                    area.bottom,
                    Some(shown.dc),
                    0,
                    0,
                    shown.width,
                    shown.height,
                    SRCCOPY,
                );
                let edge = RECT {
                    left: -part.left,
                    top: -part.top,
                    right: area.right - part.left,
                    bottom: area.bottom - part.top,
                };
                // Else a white picture would have no edge on a white page.
                paint::frame(back.dc, edge, 1, [128; 3]);
                if self.hover.get().0 {
                    self.paint_close(&back, self.close_button(window), part);
                }
                back.copy_to(dc, part, (0, 0));
            }
            let _ = EndPaint(window, &info);
        }
    }

    fn paint_close(&self, back: &Canvas, button: RECT, part: RECT) {
        let scale = self.scale();
        let at = RECT {
            left: button.left - part.left,
            top: button.top - part.top,
            right: button.right - part.left,
            bottom: button.bottom - part.top,
        };
        let color = if self.hover.get().1 {
            design::DANGER
        } else {
            design::RAISED
        };
        let look = Shape {
            corner: (8.0 * scale) as f32,
            fill: (color, 0.95),
            line: None,
        };
        if let Some(shape) = paint::shape(at.right - at.left, at.bottom - at.top, look) {
            shape.lay_over(back.dc, (at.left, at.top));
        }
        let mut sign = self.sign.borrow_mut();
        if sign.as_ref().is_none_or(|(old, _)| *old != scale) {
            *sign = Some((scale, Font::new(SIGNS, 10.0 * scale, 400)));
        }
        if let Some((_, font)) = &*sign {
            font.write(back.dc, at, "\u{e8bb}", [255; 3]);
        }
    }

    /// Keeps the point under the pointer where it is.
    fn resize(&self, window: HWND, factor: f64, at: (f64, f64)) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let least = LEAST * self.scale();
        self.set_frame(
            window,
            resized(self.frame.get(), self.natural, least, factor, at),
        );
    }

    fn set_frame(&self, window: HWND, frame: PointRect) {
        self.frame.set(frame);
        let (x, y, width, height) = whole(frame);
        // SAFETY: the window is valid.
        unsafe {
            let how = SWP_NOACTIVATE;
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, width, height, how);
            let _ = InvalidateRect(Some(window), None, false);
        }
    }

    fn mouse(&self, window: HWND, message: u32, at: (i32, i32)) {
        let point = POINT { x: at.0, y: at.1 };
        let on_button = paint::has(self.close_button(window), point);
        // SAFETY: the window is valid, and the structure knows its size.
        unsafe {
            match message {
                WM_LBUTTONDBLCLK if !on_button => self.finish(Wish::Edit),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if on_button => self.finish(Wish::Close),
                WM_LBUTTONDOWN => {
                    self.held.set(Some(at));
                    SetCapture(window);
                }
                WM_LBUTTONUP if self.held.take().is_some() => {
                    let _ = ReleaseCapture();
                }
                WM_MOUSEMOVE => {
                    if let Some(held) = self.held.get() {
                        let now = window_frame(window);
                        let frame = PointRect {
                            x: now.x + f64::from(at.0 - held.0),
                            y: now.y + f64::from(at.1 - held.1),
                            ..self.frame.get()
                        };
                        self.frame.set(frame);
                        let (x, y, width, height) = whole(frame);
                        let how = SWP_NOACTIVATE;
                        let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, width, height, how);
                        return;
                    }
                    if !self.hover.get().0 {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: window,
                            dwHoverTime: 0,
                        });
                    }
                    self.set_hover(window, (true, on_button));
                }
                _ => {}
            }
        }
    }

    fn key(&self, key: u16) -> bool {
        // SAFETY: a plain value.
        let control = unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0;
        let wish = match (control, key) {
            (_, key) if key == VK_ESCAPE.0 => Wish::Close,
            (true, 0x43) => Wish::Copy,
            (true, 0x53) => Wish::Save,
            (true, 0x45) => Wish::Edit,
            (true, 0x57) => Wish::Close,
            _ => return false,
        };
        self.finish(wish);
        true
    }

    /// Returns what the user chose.
    fn menu(&self, window: HWND, (x, y): (i32, i32)) {
        const ACTUAL_SIZE: usize = 4;
        let entries = [
            (1, w!("&Edit\tCtrl+E")),
            (2, w!("&Copy\tCtrl+C")),
            (3, w!("&Save\tCtrl+S")),
            (0, PCWSTR::null()),
            (ACTUAL_SIZE, w!("&Actual Size")),
            (0, PCWSTR::null()),
            (5, w!("C&lose\tEsc")),
        ];
        // SAFETY: the menu is valid until it is destroyed, and the titles are constants.
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (id, title) in entries {
                let kind = if id == 0 { MF_SEPARATOR } else { MF_STRING };
                let _ = AppendMenuW(menu, kind, id, title);
            }
            let _ = SetForegroundWindow(window);
            let how = TPM_RETURNCMD | TPM_NONOTIFY;
            let chosen = TrackPopupMenu(menu, how, x, y, None, window, None);
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        };
        match chosen {
            1 => self.finish(Wish::Edit),
            2 => self.finish(Wish::Copy),
            3 => self.finish(Wish::Save),
            ACTUAL_SIZE => {
                let back = self.natural.0 / self.frame.get().width;
                self.resize(window, back, (0.5, 0.5));
            }
            5 => self.finish(Wish::Close),
            _ => {}
        }
    }
}

fn client(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: Windows writes one rectangle.
    let _ = unsafe { GetClientRect(window, &mut area) };
    area
}

extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the number is null or the data of the living pin. Another `Rc` keeps the data until
    // this message is done, even if the pin is dropped meanwhile.
    let view = unsafe {
        let view = GetWindowLongPtrW(window, GWLP_USERDATA) as *const View;
        (!view.is_null()).then(|| {
            Rc::increment_strong_count(view);
            Rc::from_raw(view)
        })
    };
    let at = events::point(lparam.0);
    if let Some(view) = view {
        match message {
            WM_PAINT => {
                view.paint(window);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEMOVE => {
                view.mouse(window, message, at);
                if message != WM_LBUTTONDOWN {
                    return LRESULT(0);
                }
            }
            WM_MOUSELEAVE => view.set_hover(window, (false, false)),
            WM_CAPTURECHANGED => view.held.set(None),
            WM_MOUSEWHEEL => {
                let steps = f64::from((wparam.0 >> 16) as u16 as i16) / 120.0;
                let mut point = POINT { x: at.0, y: at.1 };
                // SAFETY: Windows changes one point.
                let _ = unsafe { ScreenToClient(window, &mut point) };
                let area = client(window);
                let part =
                    |at: i32, side: i32| (f64::from(at) / f64::from(side.max(1))).clamp(0.0, 1.0);
                let at = (part(point.x, area.right), part(point.y, area.bottom));
                view.resize(window, (steps / 10.0).exp(), at);
                return LRESULT(0);
            }
            WM_CONTEXTMENU => {
                let frame = view.frame.get();
                // With the keyboard, there is no place.
                let at = if at == (-1, -1) {
                    (frame.x as i32 + 16, frame.y as i32 + 16)
                } else {
                    at
                };
                view.menu(window, at);
                return LRESULT(0);
            }
            // Alt+F4 and other programs. Windows would only remove the window.
            WM_CLOSE => {
                view.finish(Wish::Close);
                return LRESULT(0);
            }
            WM_KEYDOWN if view.key(wparam.0 as u16) => return LRESULT(0),
            _ => {}
        }
    }
    // SAFETY: passes on exactly what arrived.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PointRect {
        PointRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_pin_starts_in_the_middle_and_fits() {
        let screen = rect(-1000.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            in_middle(screen, (200, 100)),
            rect(-600.0, 350.0, 200.0, 100.0)
        );
        let large = in_middle(screen, (10_000, 100));
        assert!((large.width - 700.0).abs() < 0.01 && (large.height - 7.0).abs() < 0.01);
    }

    #[test]
    fn resizing_keeps_the_shape_the_point_and_the_limits() {
        let start = rect(100.0, 100.0, 200.0, 100.0);
        let natural = (200.0, 100.0);
        let larger = resized(start, natural, LEAST, 2.0, (0.5, 0.0));
        assert_eq!(larger, rect(0.0, 100.0, 400.0, 200.0));
        let most = resized(start, natural, LEAST, 99.0, (0.0, 0.0));
        assert_eq!(most.width, 800.0);
        let least = resized(start, natural, LEAST, 0.001, (0.0, 0.0));
        assert_eq!((least.width, least.height), (96.0, 48.0));
        // Already below the limit: it does not jump.
        let small = rect(0.0, 0.0, 20.0, 10.0);
        assert_eq!(resized(small, (20.0, 10.0), LEAST, 0.5, (0.0, 0.0)), small);
    }
}
