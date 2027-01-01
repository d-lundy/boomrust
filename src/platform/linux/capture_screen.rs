//! The capture screen: what it shows, and what the mouse and the keyboard do on it.
//!
//! It knows neither X11 nor Wayland. Those pass on events, ask which parts changed, and let it
//! draw them. Everything is in pixels of the picture, counted from its top left.

use super::{
    canvas::{Canvas, Frame, Layer, Letters, Shape, WHITE},
    capture::Shot,
};
use crate::{
    core::{
        color::ColorFormat,
        design::{ACCENT, CONTROL, FOCUS, HOVER, RAISED, TEXT},
        document::Color,
        geometry::Area,
        parts::parts_at,
        picture::Picture,
        ruler::{self, size_text},
        selection::{self, PixelRect, PointRect},
        settings::Switch,
        shortcut::Then,
    },
    ui::icons,
};

// Sizes in the units of a display at 100%.
const LABEL_FONT_SIZE: f64 = 12.0;
const LABEL_HEIGHT: f64 = 20.0;
const LABEL_GAP: f64 = 6.0;
/// The magnifier shows this many pixels in each direction, this many times larger.
const MAGNIFIER_PIXELS: i32 = 15;
const MAGNIFIER_ZOOM: f64 = 8.0;
/// How light the screen stays around the selection, out of 256.
const LIGHT: u32 = 154;
/// A press that moves less than this is a click.
const DRAG_START: f64 = 3.0;

/// The ruler, and the pixel in the middle of the magnifier.
const RED: Color = [255, 51, 51];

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Return,
    Tab,
    Space,
    Left,
    Right,
    Up,
    Down,
    /// Alt itself.
    Option,
    /// In lower case, also with Shift.
    Letter(char),
}

/// The keys that are held while another one is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
}

/// What can happen to a window, the same on X11 and Wayland.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    PointerMoved(f64, f64),
    PointerLeft,
    LeftDown,
    LeftUp,
    RightDown,
    /// Up is more than zero.
    Scrolled(f64),
    KeyDown(Key, Held),
    KeyUp(Key),
}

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

/// What the mouse button is doing.
#[derive(Clone, Copy)]
enum Press {
    Up,
    /// Pressed here, but not moved far enough to be a drag.
    Click((f64, f64)),
    Drag((f64, f64)),
    /// On this button of the bar.
    Button(usize),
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

struct Button {
    title: &'static str,
    icon: &'static str,
    keys: &'static str,
    outcome: fn(PixelRect) -> Outcome,
}

const BUTTONS: [Button; 7] = [
    Button {
        title: "Copy",
        icon: icons::DUPLICATE,
        keys: "Enter or Ctrl+C",
        outcome: Outcome::Copy,
    },
    Button {
        title: "Save",
        icon: icons::SAVE,
        keys: "Ctrl+S",
        outcome: Outcome::Save,
    },
    Button {
        title: "Edit",
        icon: icons::PEN,
        keys: "Ctrl+E",
        outcome: Outcome::Edit,
    },
    Button {
        title: "Pin",
        icon: icons::PIN,
        keys: "Ctrl+P",
        outcome: Outcome::Pin,
    },
    Button {
        title: "Scroll",
        icon: icons::SCROLL,
        keys: "Ctrl+L",
        outcome: Outcome::Scroll,
    },
    Button {
        title: "Record",
        icon: icons::RECORD,
        keys: "Ctrl+R",
        outcome: Outcome::Record,
    },
    Button {
        title: "Cancel",
        icon: icons::CLOSE,
        keys: "Esc",
        outcome: |_| Outcome::Cancel,
    },
];

/// Where the magnifier is, the pixel in its middle, and its color.
type Magnified = (Area, (i32, i32), Color);

type Room = (PixelRect, [PixelRect; 6]);

pub struct CaptureScreen {
    shot: Shot,
    options: Options,
    letters: Letters,
    highlights: bool,
    magnifies: bool,
    /// How much larger than usual everything is.
    scale: f64,
    pixels: (u32, u32),
    press: Press,
    /// Where the pointer is.
    pointer: (f64, f64),
    /// While Space is down, a drag moves the whole selection.
    holds_space: bool,
    selection: Option<PixelRect>,
    /// What the ruler measures around the pointer, and the lines that show it.
    room: Option<Room>,
    parts: Parts,
    hint: (Area, String),
    label: Option<(Area, String)>,
    /// The window or part under the pointer.
    window_mark: Option<Area>,
    magnifier: Option<Magnified>,
    /// The place of the bar, once it shows.
    bar: Option<Area>,
    bar_size: (i32, i32),
    /// The buttons that show, with their left end inside the bar and their width.
    buttons: Vec<(&'static Button, i32, i32)>,
    hovered: Option<usize>,
    /// The button that has the keyboard.
    focused: Option<usize>,
    /// What the button under the pointer is for.
    tip: Option<(Area, String)>,
    changed: Vec<Area>,
    outcomes: Vec<Outcome>,
}

fn whole(at: PointRect) -> Area {
    Area::new(
        at.x.round() as i32,
        at.y.round() as i32,
        (at.x + at.width).round() as i32,
        (at.y + at.height).round() as i32,
    )
}

fn area_of(area: PixelRect) -> Area {
    whole(area.to_points(1.0))
}

fn has(area: Area, at: (f64, f64)) -> bool {
    (f64::from(area.left)..f64::from(area.right)).contains(&at.0)
        && (f64::from(area.top)..f64::from(area.bottom)).contains(&at.1)
}

impl CaptureScreen {
    pub fn new(shot: Shot, options: Options) -> Self {
        let scale = shot.display.scale;
        let mut letters = Letters::new();
        let start = match options.then {
            Then::Record => "To record, drag, or click ",
            Then::Text => "To copy text, drag, or click ",
            _ => "Drag, or click ",
        };
        let click = if shot.windows.is_empty() {
            "for everything"
        } else {
            "a window"
        };
        let mut words = format!("{start}{click}        Alt  part of it");
        if options.last.is_some() {
            words.push_str("        R  last area");
        }
        words.push_str("        C  copy color");
        if !shot.windows.is_empty() {
            words.push_str("        W  windows");
        }
        words.push_str("        M  magnifier        Esc  cancel");
        let is_picking = options.then.looks_at_pixels();
        if is_picking {
            words = match options.then {
                Then::Measure => {
                    "Point at something and click, or drag over it        ← ↑ ↓ →  by one pixel        Esc  ends it"
                }
                _ => "Click a color to copy it        ← ↑ ↓ →  by one pixel        Esc  ends it",
            }
            .into();
        }
        let (width, height) = (
            f64::from(shot.picture.width),
            f64::from(shot.picture.height),
        );
        let long = f64::from(letters.measure(&words, (LABEL_FONT_SIZE * scale) as f32, false));
        let (long, high) = (long + 24.0 * scale, LABEL_HEIGHT * scale);
        let hint = whole(PointRect {
            x: (width - long) / 2.0,
            y: height - high - 28.0 * scale,
            width: long,
            height: high,
        });
        let mut screen = Self {
            pixels: shot.pixels(),
            changed: vec![shot.picture.area()],
            shot,
            highlights: options.highlight_windows && !is_picking,
            magnifies: options.magnifier || is_picking,
            options,
            letters,
            scale,
            press: Press::Up,
            pointer: (-1.0, -1.0),
            holds_space: false,
            selection: None,
            room: None,
            parts: Parts::default(),
            hint: (hint, words),
            label: None,
            window_mark: None,
            magnifier: None,
            bar: None,
            bar_size: (0, 0),
            buttons: Vec::new(),
            hovered: None,
            focused: None,
            tip: None,
            outcomes: Vec::new(),
        };
        screen.add_buttons();
        screen
    }

    pub fn shot(&self) -> &Shot {
        &self.shot
    }

    /// The pixel whose color the user looks at.
    pub fn pointed(&self) -> Option<PixelRect> {
        let (_, (x, y)) = self.color_at(self.pointer)?;
        Some(PixelRect {
            x,
            y,
            width: 1,
            height: 1,
        })
    }

    pub fn selection(&self) -> Option<PixelRect> {
        self.selection
    }

    /// The user selects on another display now.
    pub fn forget_selection(&mut self) {
        if self.selection.is_some() {
            self.select(None);
        }
    }

    /// Where a button is, for tests.
    pub fn button(&self, title: &str) -> Option<Area> {
        let at = self.buttons.iter().position(|(b, ..)| b.title == title)?;
        self.button_area(at)
    }

    /// What the user decided since the last call.
    pub fn outcomes(&mut self) -> Vec<Outcome> {
        std::mem::take(&mut self.outcomes)
    }

    /// The parts that look different since the last call. They can overlap.
    pub fn changes(&mut self) -> Vec<Area> {
        let all = self.shot.picture.area();
        let mut areas = std::mem::take(&mut self.changed);
        for area in &mut areas {
            *area = area.intersect(all);
        }
        areas.retain(|area| !area.is_empty());
        areas
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::PointerMoved(x, y) => self.mouse_moved((x, y)),
            Event::PointerLeft => {
                if matches!(self.press, Press::Up) {
                    self.point_at((-1.0, -1.0));
                }
            }
            Event::LeftDown => self.mouse_down(),
            Event::LeftUp => self.mouse_up(),
            Event::RightDown => self.finish(Outcome::Cancel),
            Event::Scrolled(steps) => self.scroll_parts(steps),
            Event::KeyDown(key, held) => self.key_down(key, held),
            Event::KeyUp(Key::Space) => self.holds_space = false,
            Event::KeyUp(Key::Option) => self.want_parts(false),
            Event::KeyUp(_) => {}
        }
    }

    /// Sizes as for a display at 100%, in pixels.
    fn px(&self, size: f64) -> i32 {
        (size * self.scale).round() as i32
    }

    fn size(&self) -> (f64, f64) {
        (self.pixels.0.into(), self.pixels.1.into())
    }

    fn add_buttons(&mut self) {
        let (gap, side) = (self.px(6.0), self.px(32.0));
        let mut x = gap;
        let (can_record, can_scroll) = (self.options.can_record, self.options.can_scroll);
        for button in BUTTONS
            .iter()
            .filter(|button| can_record || button.title != "Record")
            .filter(|button| can_scroll || button.title != "Scroll")
        {
            let width = if self.options.icon_buttons {
                side
            } else {
                let size = (13.0 * self.scale) as f32;
                self.letters.measure(button.title, size, true) + self.px(28.0)
            };
            self.buttons.push((button, x, width));
            x += width + gap;
        }
        self.bar_size = (x, side + 2 * gap);
    }

    fn button_area(&self, at: usize) -> Option<Area> {
        let bar = self.bar?;
        let (_, left, width) = self.buttons.get(at)?;
        let gap = self.px(6.0);
        let left = bar.left + left;
        Some(Area::new(
            left,
            bar.top + gap,
            left + width,
            bar.bottom - gap,
        ))
    }

    fn button_at(&self, at: (f64, f64)) -> Option<usize> {
        (0..self.buttons.len()).find(|n| self.button_area(*n).is_some_and(|area| has(area, at)))
    }

    fn press_button(&mut self, at: usize) {
        if let Some((button, ..)) = self.buttons.get(at) {
            self.finish_with(button.outcome);
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        self.outcomes.push(outcome);
    }

    /// Whether a click is about the pixel under the pointer, not about a window.
    fn is_picking(&self) -> bool {
        self.options.then.looks_at_pixels()
    }

    /// Copies the color under the pointer, or the size of what is there.
    fn pick(&mut self) {
        if self.options.then == Then::Measure {
            let area = self.selection.or(self.room.map(|(room, _)| room));
            return area.map_or((), |area| self.finish(Outcome::Measure(area)));
        }
        if let Some((color, _)) = self.color_at(self.pointer) {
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

    /// Something is selected. A shortcut may already say what to do with it.
    fn selected(&mut self) {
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
    fn finish_with(&mut self, outcome: fn(PixelRect) -> Outcome) {
        let Some(area) = self.selection else {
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

    // The mouse

    fn mouse_moved(&mut self, at: (f64, f64)) {
        match self.press {
            Press::Up => self.point_at(at),
            Press::Button(_) => self.hover(self.button_at(at)),
            Press::Click(_) | Press::Drag(_) => self.mouse_dragged(at),
        }
    }

    fn mouse_down(&mut self) {
        let at = self.pointer;
        self.focus(None);
        if let Some(button) = self.button_at(at) {
            self.press = Press::Button(button);
        } else if self.bar.is_none_or(|bar| !has(bar, at)) {
            self.press = Press::Click(at);
        }
    }

    /// With the button down.
    fn mouse_dragged(&mut self, end: (f64, f64)) {
        if self.options.then == Then::Color {
            return self.point_at(end);
        }
        let start = match self.press {
            Press::Up | Press::Button(_) => return,
            Press::Click(start)
                if (end.0 - start.0).hypot(end.1 - start.1) < DRAG_START * self.scale =>
            {
                return;
            }
            Press::Drag(start) if self.holds_space => {
                let before = self.pointer;
                (start.0 + end.0 - before.0, start.1 + end.1 - before.1)
            }
            Press::Click(start) | Press::Drag(start) => start,
        };
        self.press = Press::Drag(start);
        // The pixels under both ends belong to the selection.
        let low = (start.0.min(end.0).floor(), start.1.min(end.1).floor());
        let high = (
            start.0.max(end.0).floor() + 1.0,
            start.1.max(end.1).floor() + 1.0,
        );
        self.select(selection::from_drag(low, high, 1.0, self.pixels));
        self.point_at(end);
    }

    fn mouse_up(&mut self) {
        let press = std::mem::replace(&mut self.press, Press::Up);
        if self.is_picking() {
            match press {
                Press::Click(_) => self.pick(),
                Press::Drag(_) => self.selected(),
                Press::Up | Press::Button(_) => {}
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
                let area = window.unwrap_or_else(|| PixelRect::whole(self.pixels));
                self.select(Some(area));
            }
            // The buttons appear once the drag is over.
            Press::Drag(_) => self.select(self.selection),
            Press::Button(button) => {
                if self.button_at(self.pointer) == Some(button) {
                    self.press_button(button);
                }
                return;
            }
            Press::Up => return,
        }
        self.point_at(self.pointer);
        self.selected();
    }

    // The keyboard

    fn key_down(&mut self, key: Key, held: Held) {
        let step = if held.shift { 10 } else { 1 };
        match key {
            Key::Escape => self.finish(Outcome::Cancel),
            Key::Return | Key::Space if self.is_picking() => self.pick(),
            Key::Return => match self.focused {
                Some(button) => self.press_button(button),
                None => self.finish_with(Outcome::Copy),
            },
            Key::Left => self.arrow(-step, 0, held.option),
            Key::Right => self.arrow(step, 0, held.option),
            Key::Up => self.arrow(0, -step, held.option),
            Key::Down => self.arrow(0, step, held.option),
            Key::Space => match self.focused {
                Some(button) => self.press_button(button),
                None => self.holds_space = true,
            },
            Key::Tab => self.next_button(held.shift),
            Key::Option => self.want_parts(true),
            Key::Letter(_) if held.option => {}
            Key::Letter(letter) if held.control => self.command(letter),
            Key::Letter(letter) => self.letter(letter),
        }
    }

    fn want_parts(&mut self, is_on: bool) {
        let is_on = is_on && !self.is_picking();
        if std::mem::replace(&mut self.parts.is_on, is_on) != is_on {
            self.point_at(self.pointer);
        }
    }

    /// Keys held together with Ctrl.
    fn command(&mut self, letter: char) {
        match letter {
            _ if self.is_picking() => {}
            'a' => {
                self.select(Some(PixelRect::whole(self.pixels)));
                self.point_at(self.pointer);
                self.selected();
            }
            'c' => self.finish_with(Outcome::Copy),
            's' => self.finish_with(Outcome::Save),
            'e' => self.finish_with(Outcome::Edit),
            'p' => self.finish_with(Outcome::Pin),
            'l' => self.finish_with(Outcome::Scroll),
            'r' => self.finish_with(Outcome::Record),
            _ => {}
        }
    }

    fn letter(&mut self, letter: char) {
        if !matches!(self.press, Press::Up) {
            return;
        }
        match letter {
            'c' => self.pick(),
            _ if self.is_picking() => {}
            'r' => {
                if let Some(last) = self.options.last {
                    self.select(Some(last));
                    self.point_at(self.pointer);
                    self.selected();
                }
            }
            'w' => {
                self.highlights = !self.highlights;
                self.point_at(self.pointer);
                self.finish(Outcome::Switched(Switch::HighlightWindows, self.highlights));
            }
            'm' => {
                self.magnifies = !self.magnifies;
                self.point_at(self.pointer);
                self.finish(Outcome::Switched(Switch::Magnifier, self.magnifies));
            }
            _ => {}
        }
    }

    /// Moves the selection by 1 pixel, or 10 with Shift. With Alt, changes its size. While a color is
    /// picked, moves the pixel that is looked at.
    fn arrow(&mut self, x: i32, y: i32, resize: bool) {
        if self.is_picking() {
            let by = (x.into(), y.into());
            return self.point_at(selection::nudged(self.pointer, by, self.size(), 1.0));
        }
        if let Some(area) = self.selection {
            self.select(Some(if resize {
                area.resized(x, y, self.pixels)
            } else {
                area.moved(x, y, self.pixels)
            }));
        }
    }

    fn next_button(&mut self, back: bool) {
        if self.bar.is_some() {
            let count = self.buttons.len();
            let next = match (self.focused, back) {
                (None, false) => 0,
                (None, true) => count - 1,
                (Some(now), false) => (now + 1) % count,
                (Some(now), true) => (now + count - 1) % count,
            };
            self.focus(Some(next));
        }
    }

    fn focus(&mut self, button: Option<usize>) {
        let before = std::mem::replace(&mut self.focused, button);
        if before != button {
            self.button_changed(before);
            self.button_changed(button);
        }
    }

    fn button_changed(&mut self, button: Option<usize>) {
        let area = button.and_then(|at| self.button_area(at));
        self.changed.extend(area);
    }

    fn hover(&mut self, button: Option<usize>) {
        let before = std::mem::replace(&mut self.hovered, button);
        if before == button {
            return;
        }
        self.button_changed(before);
        self.button_changed(button);
        let old = self.tip.take();
        self.changed.extend(old.map(|(place, _)| place));
        self.tip = button.and_then(|at| self.tip_for(at));
        let new = self.tip.as_ref().map(|(place, _)| *place);
        self.changed.extend(new);
    }

    /// The keys of a button, below or above the bar.
    fn tip_for(&mut self, at: usize) -> Option<(Area, String)> {
        let (bar, area) = (self.bar?, self.button_area(at)?);
        let (button, ..) = self.buttons.get(at)?;
        // An icon alone needs its name too.
        let text = match self.options.icon_buttons {
            true => format!("{}  {}", button.title, button.keys),
            false => button.keys.into(),
        };
        let size = (LABEL_FONT_SIZE * self.scale) as f32;
        let width = self.letters.measure(&text, size, false) + self.px(16.0);
        let (height, gap) = (self.px(LABEL_HEIGHT + 4.0), self.px(4.0));
        let middle = i32::midpoint(area.left, area.right);
        let most = (self.shot.picture.width - width).max(0);
        let left = (middle - width / 2).clamp(0, most);
        let top = if bar.bottom + gap + height <= self.shot.picture.height {
            bar.bottom + gap
        } else {
            bar.top - gap - height
        };
        Some((Area::new(left, top, left + width, top + height), text))
    }

    // What is selected and what shows

    fn select(&mut self, area: Option<PixelRect>) {
        let line = self.px(1.0).max(1);
        // The border sits outside the selection so it hides none of it.
        let border = |area: PixelRect| area_of(area).grow(line);
        let before = std::mem::replace(&mut self.selection, area);
        match (before, area) {
            // What was inside and still is looks the same.
            (Some(before), Some(area)) => {
                let (old, new) = (border(before), border(area));
                let same = area_of(before).intersect(area_of(area));
                if same.is_empty() {
                    self.changed.extend([old, new]);
                } else if before != area {
                    let all = old.union(new);
                    self.changed.extend([
                        Area::new(all.left, all.top, all.right, same.top),
                        Area::new(all.left, same.bottom, all.right, all.bottom),
                        Area::new(all.left, same.top, same.left, same.bottom),
                        Area::new(same.right, same.top, all.right, same.bottom),
                    ]);
                }
            }
            (before, area) => self.changed.extend(before.or(area).map(border)),
        }
        if before.is_none() != area.is_none() {
            self.changed.push(self.hint.0);
        }
        let label = area.map(|area| {
            let text = self.size_of(area);
            let letters = (LABEL_FONT_SIZE * self.scale) as f32;
            let size = (
                f64::from(self.letters.measure(&text, letters, false)) + 12.0 * self.scale,
                LABEL_HEIGHT * self.scale,
            );
            let (x, y) = selection::label_origin(area.to_points(1.0), size, self.size());
            let place = PointRect {
                x: x.round(),
                y: y.round(),
                width: size.0.round(),
                height: size.1.round(),
            };
            (whole(place), text)
        });
        let old = std::mem::replace(&mut self.label, label);
        self.changed.extend(old.map(|(place, _)| place));
        self.changed
            .extend(self.label.as_ref().map(|(place, _)| *place));
        let choosing = area.is_none() || matches!(self.press, Press::Drag(_));
        self.place_buttons(area.filter(|_| !choosing));
    }

    /// Next to the area, or nowhere.
    fn place_buttons(&mut self, area: Option<PixelRect>) {
        let (width, height) = self.bar_size;
        let bar = area.map(|area| {
            let size = (f64::from(width), f64::from(height));
            let above = (LABEL_HEIGHT + LABEL_GAP) * self.scale;
            let points = area.to_points(1.0);
            let (x, y) = selection::buttons_origin(points, size, above, self.size());
            whole(PointRect {
                x: x.round(),
                y: y.round(),
                width: size.0,
                height: size.1,
            })
        });
        if self.bar == bar {
            return;
        }
        self.hover(None);
        self.changed.extend(self.bar);
        self.changed.extend(bar);
        self.bar = bar;
        if bar.is_none() {
            // A hidden button must not keep the keyboard.
            self.focused = None;
        }
    }

    /// Shows the window and the pixels under the pointer.
    fn point_at(&mut self, at: (f64, f64)) {
        self.pointer = at;
        let on_screen = has(self.shot.picture.area(), at);
        let dragging = matches!(self.press, Press::Drag(_));
        let choosing = self.selection.is_none() || dragging;

        let looks_for_window = on_screen && choosing && !dragging;
        let part = looks_for_window.then(|| self.part_at(at)).flatten();
        let window = (self.highlights && looks_for_window)
            .then(|| selection::topmost(&self.shot.windows, at))
            .flatten()
            .and_then(|window| PixelRect::from_points(window, 1.0, self.pixels));
        let mark = part.or(window).map(area_of);
        let old = std::mem::replace(&mut self.window_mark, mark);
        if old != mark {
            self.changed.extend(old);
            self.changed.extend(mark);
        }

        let measures = self.options.then == Then::Measure && on_screen && !dragging;
        let room = measures.then(|| self.room_at(at)).flatten();
        let old = std::mem::replace(&mut self.room, room);
        if old != room {
            for (_, lines) in [old, room].into_iter().flatten() {
                self.changed.extend(lines.map(area_of));
            }
        }

        let magnify = self.magnifies && on_screen && choosing;
        let magnifier = magnify.then(|| self.color_at(at)).flatten();
        let magnifier = magnifier.map(|(color, (x, y))| {
            let side = self.magnifier_side();
            let size = (f64::from(side), f64::from(side + self.px(LABEL_HEIGHT)));
            let (left, top) = selection::magnifier_origin(at, size, self.size());
            let place = whole(PointRect {
                x: left.round(),
                y: top.round(),
                width: size.0,
                height: size.1,
            });
            (place, (x as i32, y as i32), color)
        });
        let old = std::mem::replace(&mut self.magnifier, magnifier);
        if old != magnifier {
            self.changed.extend(old.map(|(place, ..)| place));
            self.changed.extend(magnifier.map(|(place, ..)| place));
        }
        self.hover(self.button_at(at));
    }

    fn zoom(&self) -> i32 {
        self.px(MAGNIFIER_ZOOM)
    }

    fn magnifier_side(&self) -> i32 {
        MAGNIFIER_PIXELS * self.zoom()
    }

    /// The color under a point of the screen, and which pixel that is.
    fn color_at(&self, at: (f64, f64)) -> Option<(Color, (u32, u32))> {
        if !has(self.shot.picture.area(), at) {
            return None;
        }
        let (x, y) = (at.0 as u32, at.1 as u32);
        Some((self.shot.picture.color(x, y)?, (x, y)))
    }

    /// The room around a point, and the lines that show it.
    fn room_at(&self, at: (f64, f64)) -> Option<Room> {
        let pixel = (at.0 as u32, at.1 as u32);
        let room = ruler::room_at(pixel, self.pixels, |area| self.shot.part(area).ok())?;
        let lines = ruler::lines(room, pixel, self.scale, self.pixels);
        Some((room, lines))
    }

    /// The part of a window that a click would take, if Alt is down. Where the desktop does not
    /// tell where the windows are, it is a part of the whole display.
    fn part_at(&mut self, at: (f64, f64)) -> Option<PixelRect> {
        const LEAST: f64 = 24.0;
        if !self.parts.is_on {
            return None;
        }
        let window = match self.shot.windows.is_empty() {
            true => PixelRect::whole(self.pixels),
            false => {
                let window = selection::topmost(&self.shot.windows, at)?;
                PixelRect::from_points(window, 1.0, self.pixels)?
            }
        };
        let parts = &mut self.parts;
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
    fn scroll_parts(&mut self, steps: f64) {
        let parts = &mut self.parts;
        if !parts.is_on {
            return;
        }
        parts.scrolled += steps;
        let whole = parts.scrolled.trunc();
        parts.scrolled -= whole;
        let larger = parts.larger.saturating_add_signed(whole as isize);
        parts.larger = larger.min(parts.found.len());
        if whole != 0.0 {
            self.point_at(self.pointer);
        }
    }

    // Drawing

    /// Draws everything inside `part`, for windows that forget what was there.
    pub fn draw(&mut self, frame: &mut Frame, part: Area) {
        if self.is_picking() {
            // Pixels are shown as they are.
            frame.copy(&self.shot.picture, part);
        } else {
            frame.copy_dimmed(&self.shot.picture, part, LIGHT);
        }
        if let Some(area) = self.selection.map(area_of) {
            frame.copy(&self.shot.picture, area.intersect(part));
            let line = self.px(1.0).max(1);
            // White could not be seen on a screen that is not darker.
            let color = match self.options.then {
                Then::Measure => RED,
                _ => WHITE,
            };
            frame.border(area.grow(line), line, color, part);
        }
        if let Some((_, lines)) = self.room {
            for line in lines {
                frame.fill(area_of(line).intersect(part), RED);
            }
        }
        if let Some(mark) = self.window_mark {
            frame.tint(mark.intersect(part), ACCENT, 0.22);
            frame.border(mark, self.px(2.0), ACCENT, part);
        }
        if let Some((place, text)) = self.label.clone() {
            self.draw_text(frame, place, &text, 4.0, part);
        }
        if self.selection.is_none() {
            let (place, text) = self.hint.clone();
            self.draw_text(frame, place, &text, 6.0, part);
        }
        if let Some((place, pixel, color)) = self.magnifier
            && place.touches(part)
        {
            self.draw_magnifier(frame, place, pixel, color, part);
        }
        if let Some(bar) = self.bar
            && bar.touches(part)
        {
            let look = Shape {
                corner: (12.0 * self.scale) as f32,
                fill: (RAISED, 1.0),
                line: Some((self.scale as f32, CONTROL)),
            };
            if let Some(shape) = Layer::shape(bar.width(), bar.height(), look) {
                frame.lay_over(&shape, (bar.left, bar.top), part);
            }
            for at in 0..self.buttons.len() {
                self.draw_button(frame, at, part);
            }
        }
        if let Some((place, text)) = self.tip.clone() {
            self.draw_text(frame, place, &text, 6.0, part);
        }
    }

    fn draw_text(&mut self, frame: &mut Frame, place: Area, text: &str, corner: f64, part: Area) {
        if !place.touches(part) {
            return;
        }
        let look = Shape {
            corner: (corner * self.scale) as f32,
            fill: ([0; 3], 0.75),
            line: None,
        };
        if let Some(shape) = Layer::shape(place.width(), place.height(), look) {
            frame.lay_over(&shape, (place.left, place.top), part);
        }
        let font = ((LABEL_FONT_SIZE * self.scale) as f32, false);
        self.letters.write(frame, place, text, font, WHITE, part);
    }

    fn draw_magnifier(
        &mut self,
        frame: &mut Frame,
        place: Area,
        (x, y): (i32, i32),
        color: Color,
        part: Area,
    ) {
        let (zoom, side) = (self.zoom(), self.magnifier_side());
        // At the edges of the screen, the rest stays black.
        frame.fill(place.intersect(part), [0; 3]);
        let half = MAGNIFIER_PIXELS / 2;
        let from = Area::new(x - half, y - half, x + half + 1, y + half + 1);
        let to = Area::new(place.left, place.top, place.left + side, place.top + side);
        frame.enlarge(&self.shot.picture, from, to, part);
        let line = self.px(1.0).max(1);
        let middle = Area::new(
            place.left + half * zoom,
            place.top + half * zoom,
            place.left + (half + 1) * zoom,
            place.top + (half + 1) * zoom,
        );
        frame.border(middle.grow(line), line, RED, part);
        let words = Area {
            top: place.top + side,
            ..place
        };
        let measured = (self.options.then == Then::Measure)
            .then(|| self.selection.or(self.room.map(|(room, _)| room)))
            .flatten();
        let text = match measured {
            Some(area) => self.size_of(area),
            None => self.options.colors.write_short(color),
        };
        let font = ((LABEL_FONT_SIZE * self.scale) as f32, false);
        self.letters.write(frame, words, &text, font, WHITE, part);
        frame.border(place, line, WHITE, part);
    }

    fn draw_button(&mut self, frame: &mut Frame, at: usize, part: Area) {
        let Some(area) = self.button_area(at).filter(|area| area.touches(part)) else {
            return;
        };
        let button = self.buttons[at].0;
        let is_main = button.title == "Copy";
        let fill = match (is_main, self.hovered == Some(at)) {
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
            line: (self.focused == Some(at)).then_some(((2.0 * self.scale) as f32, ring)),
        };
        if let Some(shape) = Layer::shape(area.width(), area.height(), look) {
            frame.lay_over(&shape, (area.left, area.top), part);
        }
        if self.options.icon_buttons {
            let side = self.px(18.0);
            if let Some(icon) = Layer::icon(button.icon, side as u32, TEXT) {
                let left = area.left + (area.width() as i32 - side) / 2;
                let top = area.top + (area.height() as i32 - side) / 2;
                frame.lay_over(&icon, (left, top), part);
            }
        } else {
            let font = ((13.0 * self.scale) as f32, true);
            self.letters
                .write(frame, area, button.title, font, TEXT, part);
        }
    }

    /// Everything as it looks now.
    pub fn draw_all(&mut self) -> Canvas {
        let mut canvas = self.shot.picture.clone();
        let area = canvas.area();
        self.draw(&mut canvas.frame(), area);
        canvas
    }
}
