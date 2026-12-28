//! The window of a pinned picture on X11. GNOME gets it too, through its X11 support, because its
//! Wayland has no way to keep a window on top.

use std::time::{Duration, Instant};

use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    properties::WmSizeHints,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, EventMask,
            GrabMode, KeyButMask, PropMode, StackMode, Window,
        },
    },
    wrapper::ConnectionExt as _,
};

use super::{Board, KeyMap, X11, failed};
use crate::{
    core::{geometry::Area, picture::Picture, selection::PointRect},
    platform::linux::{
        canvas::{Layer, Letters, Shape, WHITE},
        capture_screen::Key,
        keyboard,
        pin::{View, Wish, in_middle},
        system,
        wayland::{self, ForX11},
    },
};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// How often a pin moves on Sway, and how long it waits for the last word after the button went up.
/// See `Shown::follow`.
const STEP: Duration = Duration::from_millis(8);
const LAST_WORD: Duration = Duration::from_millis(20);
/// On a busy computer the last word comes later, in milliseconds. By then it could also be the mouse
/// that moves on, so only what is too far for the start of a movement counts, in pixels.
const LATEST_WORD: u32 = 250;
const FAR: i32 = 8;

/// Whether the first news of the mouse after the button went up is a correction. `after` is how many
/// milliseconds later it came, and `off` how far it is from the place before.
fn is_last_word(after: u32, off: (i32, i32)) -> bool {
    let far = off.0.abs().max(off.1.abs());
    after <= LAST_WORD.as_millis() as u32 || after <= LATEST_WORD && far >= FAR
}

struct Shown {
    x11: X11,
    keys: KeyMap,
    board: Board,
    view: View,
    /// Where it was taken with the mouse, from its top left.
    held: Option<(i32, i32)>,
    /// The same right after the button went up, and when that was, on the clock of the events.
    let_go: Option<((i32, i32), u32)>,
    /// When the window goes where the view wants it.
    due: Option<Instant>,
    clicked: Option<Instant>,
    /// Whether no window manager arranges the window, as on Sway.
    is_free: bool,
}

/// Shows the picture until the user closes it.
pub fn show(picture: Picture, place: Option<(PointRect, f64)>) -> Result<(), String> {
    let x11 = X11::connect()?;
    let around = match system::has_wayland() {
        true => Some(wayland::for_x11(x11.desktop().width)?),
        false => None,
    };
    let is_free = around.as_ref().is_some_and(|around| around.is_free);
    // The capture knows only the units of Wayland.
    // GNOME puts X11 windows only at whole units of the desktop, and leaves out the rest.
    let step = match &around {
        Some(around) if system::desktop_is("GNOME") => around.scale.max(1.0),
        _ => 1.0,
    };
    let place = place.map(|(area, scale)| match &around {
        Some(ForX11 { origin, scale, .. }) => {
            let area = PointRect {
                x: nearest((area.x - origin.0) * scale, step),
                y: nearest((area.y - origin.1) * scale, step),
                width: area.width * scale,
                height: area.height * scale,
            };
            (area, *scale)
        }
        None => (area, scale),
    });
    let (frame, scale) = place.unwrap_or_else(|| {
        let display = x11.display();
        let frame = in_middle(display.area, picture.size());
        (frame, display.scale)
    });
    let view = View::new(picture, frame, scale);
    let (x, y, width, height) = view.whole();
    let at = PointRect {
        x: x.into(),
        y: y.into(),
        width: width.into(),
        height: height.into(),
    };
    let events = EventMask::EXPOSURE
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::KEY_PRESS
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::LEAVE_WINDOW;
    let board = Board::new(&x11, at, is_free, events)?;
    describe(&x11, board.window, at)?;
    if is_free {
        let look = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        x11.connection
            .change_window_attributes(x11.screen.root, &look)
            .map_err(failed)?;
    }
    x11.connection.map_window(board.window).map_err(failed)?;
    let mut shown = Shown {
        keys: KeyMap::new(&x11)?,
        x11,
        board,
        view,
        held: None,
        let_go: None,
        due: None,
        clicked: None,
        is_free,
    };
    shown.paint()?;
    loop {
        let event = match shown.due {
            Some(due) => shown.x11.next_event(due)?,
            None => Some(shown.x11.connection.wait_for_event().map_err(failed)?),
        };
        match event {
            Some(event) => {
                if shown.answer(event)? {
                    return Ok(());
                }
            }
            None => {
                shown.due = None;
                shown.place()?;
            }
        }
    }
}

fn nearest(place: f64, step: f64) -> f64 {
    (place / step).round() * step
}

/// Asks the window manager to keep the window on top, without a frame and without the keyboard.
fn describe(x11: &X11, window: Window, at: PointRect) -> Result<(), String> {
    let (connection, atoms) = (&x11.connection, &x11.atoms);
    let set = |name, kind, values: &[u32]| {
        connection
            .change_property32(PropMode::REPLACE, window, name, kind, values)
            .map_err(failed)
            .map(|_| ())
    };
    let title = b"Pinned picture";
    for (name, kind) in [
        (atoms._NET_WM_NAME, atoms.UTF8_STRING),
        (AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()),
    ] {
        connection
            .change_property8(PropMode::REPLACE, window, name, kind, title)
            .map_err(failed)?;
    }
    let class = b"boomrust\0io.github.d-lundy.boomrust\0";
    connection
        .change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            class,
        )
        .map_err(failed)?;
    set(
        atoms._NET_WM_STATE,
        AtomEnum::ATOM,
        &[
            atoms._NET_WM_STATE_ABOVE,
            atoms._NET_WM_STATE_STICKY,
            atoms._NET_WM_STATE_SKIP_TASKBAR,
            atoms._NET_WM_STATE_SKIP_PAGER,
        ],
    )?;
    let kind = atoms._NET_WM_WINDOW_TYPE_UTILITY;
    set(atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[kind])?;
    set(
        atoms.WM_PROTOCOLS,
        AtomEnum::ATOM,
        &[atoms.WM_DELETE_WINDOW],
    )?;
    // The program the user works in keeps the keyboard.
    set(atoms._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[0])?;
    // Only the second value counts: it says that the third one has no frame.
    let hints = atoms._MOTIF_WM_HINTS;
    connection
        .change_property32(PropMode::REPLACE, window, hints, hints, &[2, 0, 0, 0, 0])
        .map_err(failed)?;
    WmSizeHints {
        position: Some((
            x11rb::properties::WmSizeHintsSpecification::UserSpecified,
            at.x as i32,
            at.y as i32,
        )),
        ..WmSizeHints::default()
    }
    .set_normal_hints(connection, window)
    .map_err(failed)?;
    Ok(())
}

impl Shown {
    fn paint(&mut self) -> Result<(), String> {
        let mut frame = self.board.frame();
        self.view.draw(&mut frame);
        let all = frame.area();
        self.board.show(&self.x11, &[all])
    }

    /// Puts the window where the view wants it.
    fn place(&mut self) -> Result<(), String> {
        let (x, y, width, height) = self.view.whole();
        let to = ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(width)
            .height(height);
        let connection = &self.x11.connection;
        connection
            .configure_window(self.board.window, &to)
            .map_err(failed)?;
        connection.flush().map_err(failed)
    }

    /// Moves with the mouse.
    ///
    /// XWayland adds the place of the mouse in the window to the place of the window. Right after a
    /// move, Sway does not know the new place yet, and the sum is wrong by that move. So on Sway the
    /// window waits a moment between two moves. When the button goes up, Sway tells the place once more
    /// if it was wrong.
    fn follow(&mut self, held: (i32, i32), mouse: (i16, i16)) -> Result<(), String> {
        self.view.frame.x = f64::from(i32::from(mouse.0) - held.0);
        self.view.frame.y = f64::from(i32::from(mouse.1) - held.1);
        if !self.is_free {
            return self.place();
        }
        self.due.get_or_insert_with(|| Instant::now() + STEP);
        Ok(())
    }

    /// Returns true when the picture should go away.
    fn answer(&mut self, event: Event) -> Result<bool, String> {
        match event {
            Event::Expose(event) if event.count == 0 => self.paint()?,
            Event::ConfigureNotify(event) if event.window != self.board.window => {
                // Sway shows this window on top, but puts the one in use above it for the mouse. Only
                // windows that it arranges count, or two pins would never stop.
                if !event.override_redirect {
                    let up = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
                    let connection = &self.x11.connection;
                    connection
                        .configure_window(self.board.window, &up)
                        .map_err(failed)?;
                    connection.flush().map_err(failed)?;
                }
            }
            Event::ConfigureNotify(event) => {
                // Window managers have the last word on the size.
                self.board.resize(&self.x11, (event.width, event.height))?;
                self.paint()?;
            }
            Event::ClientMessage(event) => {
                return Ok(event.data.as_data32()[0] == self.x11.atoms.WM_DELETE_WINDOW);
            }
            Event::LeaveNotify(_) if self.held.is_none() => {
                if self.view.point_at(None) {
                    self.paint()?;
                }
            }
            Event::MotionNotify(event) => {
                // On Wayland, the button can go up over another program, which is not told here.
                if !event.state.contains(KeyButMask::BUTTON1) {
                    self.held = None;
                }
                let (x, y) = (i32::from(event.root_x), i32::from(event.root_y));
                let let_go = self.let_go.take().filter(|(held, since)| {
                    let (left, top, ..) = self.view.whole();
                    let off = (x - held.0 - left, y - held.1 - top);
                    is_last_word(event.time.wrapping_sub(*since), off)
                });
                if let Some(held) = self.held.or(let_go.map(|(held, _)| held)) {
                    self.follow(held, (event.root_x, event.root_y))?;
                } else if self
                    .view
                    .point_at(Some((event.event_x.into(), event.event_y.into())))
                {
                    self.paint()?;
                }
            }
            Event::ButtonPress(event) => {
                self.let_go = None;
                let at = (i32::from(event.event_x), i32::from(event.event_y));
                self.view.point_at(Some(at));
                match event.detail {
                    1 if self.view.hover.1 => return Ok(true),
                    1 => {
                        self.focus(event.time);
                        let now = Instant::now();
                        let before = self.clicked.replace(now);
                        if before.is_some_and(|before| now - before < DOUBLE_CLICK) {
                            self.clicked = None;
                            self.view.send(Wish::Edit);
                        } else {
                            self.held = Some(at);
                        }
                    }
                    3 => {
                        self.focus(event.time);
                        let chosen =
                            menu(&self.x11, (event.root_x, event.root_y), self.view.scale)?;
                        return self.choose(chosen);
                    }
                    4 | 5 => {
                        let steps = if event.detail == 4 { 1.0 } else { -1.0 };
                        self.view.resize(steps, at);
                        self.place()?;
                    }
                    _ => {}
                }
            }
            Event::ButtonRelease(event) if event.detail == 1 => {
                let held = self.held.take().filter(|_| self.is_free);
                self.let_go = held.map(|held| (held, event.time));
                if self.let_go.is_some() {
                    self.due = Some(Instant::now() + LAST_WORD);
                }
            }
            Event::KeyPress(event) => {
                let state = u16::from(event.state);
                let symbol = self.keys.symbol(event.detail, state);
                let place = u32::from(event.detail).saturating_sub(8);
                let key = keyboard::on_capture_screen(symbol, place);
                let control = state & u16::from(KeyButMask::CONTROL) != 0;
                let chosen = match key {
                    Some(Key::Escape) => Choice::Wish(Wish::Close),
                    Some(Key::Letter('c')) if control => Choice::Wish(Wish::Copy),
                    Some(Key::Letter('s')) if control => Choice::Wish(Wish::Save),
                    Some(Key::Letter('e')) if control => Choice::Wish(Wish::Edit),
                    Some(Key::Letter('w')) if control => Choice::Wish(Wish::Close),
                    _ => return Ok(false),
                };
                return self.choose(Some(chosen));
            }
            _ => {}
        }
        Ok(false)
    }

    /// After a click, its keys work.
    fn focus(&self, time: u32) {
        let connection = &self.x11.connection;
        let _ = connection.set_input_focus(
            x11rb::protocol::xproto::InputFocus::PARENT,
            self.board.window,
            time,
        );
        let _ = connection.flush();
    }

    fn choose(&mut self, chosen: Option<Choice>) -> Result<bool, String> {
        match chosen {
            Some(Choice::Wish(Wish::Close)) => return Ok(true),
            Some(Choice::Wish(wish)) => self.view.send(wish),
            Some(Choice::ActualSize) => {
                self.view.actual_size();
                self.place()?;
            }
            None => {}
        }
        Ok(false)
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Wish(Wish),
    ActualSize,
}

const ENTRIES: [(&str, &str, Choice); 5] = [
    ("Edit", "Ctrl+E", Choice::Wish(Wish::Edit)),
    ("Copy", "Ctrl+C", Choice::Wish(Wish::Copy)),
    ("Save", "Ctrl+S", Choice::Wish(Wish::Save)),
    ("Actual Size", "", Choice::ActualSize),
    ("Close", "Esc", Choice::Wish(Wish::Close)),
];

/// Shows a small menu and waits for a choice.
fn menu(x11: &X11, (x, y): (i16, i16), scale: f64) -> Result<Option<Choice>, String> {
    let px = |size: f64| (size * scale).round() as i32;
    let (row, width, edge) = (px(30.0), px(190.0), px(6.0));
    let height = row * ENTRIES.len() as i32 + 2 * edge;
    let desktop = x11.desktop();
    let left = i32::from(x).min(desktop.width as i32 - width).max(0);
    let top = i32::from(y).min(desktop.height as i32 - height).max(0);
    let at = PointRect {
        x: left.into(),
        y: top.into(),
        width: width.into(),
        height: height.into(),
    };
    let events = EventMask::EXPOSURE | EventMask::KEY_PRESS;
    let mut board = Board::new(x11, at, true, events)?;
    let connection = &x11.connection;
    connection.map_window(board.window).map_err(failed)?;
    let mouse = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
    let window = board.window;
    // Clicks somewhere else close the menu.
    connection
        .grab_pointer(
            false,
            window,
            mouse,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            NONE,
            NONE,
            CURRENT_TIME,
        )
        .map_err(failed)?;
    connection
        .grab_keyboard(
            false,
            window,
            CURRENT_TIME,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        )
        .map_err(failed)?;
    let keys = KeyMap::new(x11)?;
    let mut letters = Letters::new();
    let mut marked: Option<usize> = None;
    let entry_at = |x: i16, y: i16| {
        let (x, y) = (i32::from(x), i32::from(y) - edge);
        let at = usize::try_from(y.div_euclid(row)).ok()?;
        ((0..width).contains(&x) && at < ENTRIES.len()).then_some(at)
    };
    let mut paint = |board: &mut Board, marked: Option<usize>| {
        let mut frame = board.frame();
        let all = frame.area();
        frame.fill(all, [0x2a, 0x2a, 0x30]);
        frame.border(all, 1, [0x3f, 0x3f, 0x45], all);
        for (at, (title, key, _)) in ENTRIES.iter().enumerate() {
            let top = edge + row * at as i32;
            let area = Area::new(edge, top, width - edge, top + row);
            if marked == Some(at) {
                let look = Shape {
                    corner: (6.0 * scale) as f32,
                    fill: ([0x2f, 0x6f, 0xeb], 1.0),
                    line: None,
                };
                if let Some(shape) = Layer::shape(area.width(), area.height(), look) {
                    frame.lay_over(&shape, (area.left, area.top), all);
                }
            }
            let size = (13.0 * scale) as f32;
            let left = area.left + px(10.0);
            let long = letters.measure(title, size, false);
            let words = Area::new(left, area.top, left + long, area.bottom);
            letters.write(&mut frame, words, title, (size, false), WHITE, all);
            let long = letters.measure(key, size, false);
            let right = area.right - px(10.0);
            let words = Area::new(right - long, area.top, right, area.bottom);
            let gray = [0xb4, 0xb4, 0xba];
            letters.write(&mut frame, words, key, (size, false), gray, all);
        }
        board.show(x11, &[all])
    };
    paint(&mut board, None)?;
    // The click that opened the menu ends inside it.
    let mut has_moved = false;
    let chosen = loop {
        let before = marked;
        match connection.wait_for_event().map_err(failed)? {
            Event::Expose(event) if event.window == window => paint(&mut board, marked)?,
            Event::MotionNotify(event) => {
                has_moved |= (event.root_x - x).abs() + (event.root_y - y).abs() > 4;
                marked = entry_at(event.event_x, event.event_y);
            }
            Event::ButtonPress(event) => {
                if entry_at(event.event_x, event.event_y).is_none() {
                    break None;
                }
                has_moved = true;
            }
            Event::ButtonRelease(event) if has_moved => {
                if let Some(at) = entry_at(event.event_x, event.event_y) {
                    break Some(at);
                }
            }
            Event::KeyPress(event) => {
                let symbol = keys.symbol(event.detail, event.state.into());
                let count = ENTRIES.len();
                match keyboard::on_capture_screen(symbol, 0) {
                    Some(Key::Escape) => break None,
                    Some(Key::Return | Key::Space) => break marked,
                    Some(Key::Down) => marked = Some(marked.map_or(0, |at| (at + 1) % count)),
                    Some(Key::Up) => {
                        marked = Some(marked.map_or(count - 1, |at| (at + count - 1) % count));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if marked != before {
            paint(&mut board, marked)?;
        }
    };
    let _ = connection.ungrab_pointer(CURRENT_TIME);
    let _ = connection.ungrab_keyboard(CURRENT_TIME);
    board.close(x11);
    Ok(chosen.map(|at| ENTRIES[at].2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_correction_counts_but_not_a_mouse_that_moves_on() {
        assert!(is_last_word(0, (1, 0)));
        assert!(is_last_word(20, (0, 0)));
        assert!(is_last_word(120, (-31, -10)));
        assert!(is_last_word(250, (0, 8)));
        assert!(!is_last_word(21, (3, -7)), "a hand that starts to move");
        assert!(!is_last_word(251, (-31, -10)), "too late");
    }
}
