//! The capture screen, drawn with AppKit and Core Animation.
//!
//! The picture is one layer. Dimming, borders, label and magnifier are layers above it, so
//! the picture is never drawn again.

use std::cell::{Cell, RefCell};

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSFont,
    NSFontAttributeName, NSPanel, NSPopUpMenuWindowLevel, NSTrackingArea, NSTrackingAreaOptions,
    NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use objc2_quartz_core::{
    CALayer, CATextLayer, CATransaction, kCAAlignmentCenter, kCAFilterNearest,
};

use super::{capture::Shot, push_button::PushButton};
use crate::core::{
    color::ColorFormat,
    design::{ACCENT, fractions},
    document::Color,
    parts::parts_at,
    picture::Picture,
    ruler::{self, size_text},
    selection::{self, PixelRect, PointRect},
    settings::Switch,
    shortcut::Then,
};

const LABEL_FONT_SIZE: f64 = 12.0;
const LABEL_HEIGHT: f64 = 20.0;
const LABEL_GAP: f64 = 6.0;
/// The magnifier shows this many pixels in each direction, this many times larger.
const MAGNIFIER_PIXELS: f64 = 15.0;
const MAGNIFIER_ZOOM: f64 = 8.0;
const MAGNIFIER_SIDE: f64 = MAGNIFIER_PIXELS * MAGNIFIER_ZOOM;
/// A press that moves less than this is a click.
const DRAG_START: f64 = 3.0;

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

type Done = fn(MainThreadMarker, Outcome);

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
    panel: Retained<Panel>,
    view: Retained<View>,
}

impl CaptureScreen {
    pub fn open(mtm: MainThreadMarker, shot: Shot, options: Options, done: Done) -> Self {
        let panel = Panel::new(mtm, shot.frame);
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), shot.frame.size);
        let view = View::new(mtm, shot, options, done);
        // The buttons cannot go inside the picture's view, because it brings its own layer.
        let content = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        content.addSubview(&view);
        content.addSubview(&view.ivars().buttons);
        panel.setContentView(Some(&content));
        panel.makeKeyAndOrderFront(None);
        panel.makeFirstResponder(Some(&view));
        // Send the finished picture to the screen now instead of at the end of this event.
        CATransaction::flush();
        Self { panel, view }
    }

    pub fn shot(&self) -> &Shot {
        &self.view.ivars().shot
    }

    /// The pixel whose color the user looks at.
    pub fn pointed(&self) -> Option<PixelRect> {
        let (_, (x, y)) = self.view.color_at(self.view.ivars().pointer.get())?;
        Some(PixelRect {
            x,
            y,
            width: 1,
            height: 1,
        })
    }

    /// Takes the window off the screen, for example while a dialog is open.
    pub fn hide(&self) {
        self.panel.orderOut(None);
        CATransaction::flush();
    }

    pub fn show_again(&self) {
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.view));
    }
}

impl Drop for CaptureScreen {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.setContentView(None);
        self.panel.close();
    }
}

define_class!(
    // SAFETY: NSPanel has no special subclassing rules, and this type does not implement Drop.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    struct Panel;

    impl Panel {
        // Windows without a title bar refuse the keyboard unless they ask for it.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }

    unsafe impl NSObjectProtocol for Panel {}
);

impl Panel {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        // Non-activating: the app the user is working in stays in front.
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        // SAFETY: this is NSWindow's designated initializer.
        let panel: Retained<Self> = unsafe {
            msg_send![
                super(Self::alloc(mtm).set_ivars(())),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        // SAFETY: Rust owns the panel, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(NSPopUpMenuWindowLevel);
        panel.setHidesOnDeactivate(false);
        panel.setHasShadow(false);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        panel.setFrame_display(frame, false);
        panel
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

/// The parts of the window under the pointer, while Option is down.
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

struct ViewState {
    shot: Shot,
    options: Options,
    highlights: Cell<bool>,
    magnifies: Cell<bool>,
    size: (f64, f64),
    pixels: (u32, u32),
    press: Cell<Press>,
    /// Where the pointer is.
    pointer: Cell<(f64, f64)>,
    /// While Space is down, a drag moves the whole selection.
    holds_space: Cell<bool>,
    selection: Cell<Option<PixelRect>>,
    /// What the ruler measures around the pointer.
    room: Cell<Option<PixelRect>>,
    parts: RefCell<Parts>,
    layers: Layers,
    label_text: RefCell<String>,
    buttons: Retained<NSView>,
    done: Done,
}

struct Layers {
    dim: [Retained<CALayer>; 4],
    border: Retained<CALayer>,
    label: Retained<CATextLayer>,
    /// The lines of the ruler.
    ruler: [Retained<CALayer>; 6],
    font: Retained<NSFont>,
    hint: Retained<CATextLayer>,
    window: Retained<CALayer>,
    magnifier: Retained<CALayer>,
    magnified: Retained<CALayer>,
    color: Retained<CATextLayer>,
}

define_class!(
    // SAFETY: the overridden methods follow NSView's rules, and this type does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewState]
    struct View;

    impl View {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::crosshairCursor());
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.point_at(self.location(event));
        }

        // Option goes from the window to a part of it.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let is_on = event.modifierFlags().contains(NSEventModifierFlags::Option)
                && !self.is_picking();
            let was_on = std::mem::replace(&mut self.ivars().parts.borrow_mut().is_on, is_on);
            if was_on != is_on {
                self.point_at(self.ivars().pointer.get());
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            /// Points on a trackpad, or lines of a wheel.
            const STEP: (f64, f64) = (24.0, 1.0);
            let by = event.scrollingDeltaY();
            let step = if event.hasPreciseScrollingDeltas() { STEP.0 } else { STEP.1 };
            self.scroll_parts(by / step);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().press.set(Press::Click(self.location(event)));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let state = self.ivars();
            let end = self.location(event);
            if state.options.then == Then::Color {
                return self.point_at(end);
            }
            let start = match state.press.get() {
                Press::Up => return,
                Press::Click(start) if (end.0 - start.0).hypot(end.1 - start.1) < DRAG_START => {
                    return;
                }
                Press::Drag(start) if state.holds_space.get() => {
                    let before = state.pointer.get();
                    (start.0 + end.0 - before.0, start.1 + end.1 - before.1)
                }
                Press::Click(start) | Press::Drag(start) => start,
            };
            state.press.set(Press::Drag(start));
            self.select(selection::from_drag(start, end, state.shot.scale, state.pixels));
            self.point_at(end);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let state = self.ivars();
            let press = state.press.replace(Press::Up);
            if self.is_picking() {
                match press {
                    Press::Up => {}
                    Press::Click(_) => {
                        self.point_at(self.location(event));
                        self.pick();
                    }
                    Press::Drag(_) => self.selected(),
                }
                return;
            }
            match press {
                Press::Click(at) => {
                    // A click on a window takes the window, a click on the desktop everything.
                    let window = self.part_at(at).or_else(|| {
                        let window = selection::topmost(&state.shot.windows, at)?;
                        PixelRect::from_points(window, state.shot.scale, state.pixels)
                    });
                    self.select(Some(
                        window.unwrap_or_else(|| PixelRect::whole(state.pixels)),
                    ));
                }
                // The buttons appear once the drag is over.
                Press::Drag(_) => self.select(state.selection.get()),
                Press::Up => return,
            }
            self.point_at(self.location(event));
            self.selected();
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            self.finish(Outcome::Cancel);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            const RETURN: u16 = 36;
            const KEYPAD_ENTER: u16 = 76;
            const ESCAPE: u16 = 53;
            const LEFT: u16 = 123;
            const RIGHT: u16 = 124;
            const DOWN: u16 = 125;
            const UP: u16 = 126;
            const SPACE: u16 = 49;
            match event.keyCode() {
                RETURN | KEYPAD_ENTER | SPACE if self.is_picking() => self.pick(),
                ESCAPE => self.finish(Outcome::Cancel),
                RETURN | KEYPAD_ENTER => self.finish_with(Outcome::Copy),
                LEFT => self.arrow(event, -1, 0),
                RIGHT => self.arrow(event, 1, 0),
                UP => self.arrow(event, 0, -1),
                DOWN => self.arrow(event, 0, 1),
                SPACE => self.ivars().holds_space.set(true),
                _ => self.letter(event),
            }
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            const SPACE: u16 = 49;
            if event.keyCode() == SPACE {
                self.ivars().holds_space.set(false);
            }
        }

        // Keys held together with Command arrive here.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> Bool {
            let held = event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
            let held = held - NSEventModifierFlags::CapsLock;
            let key = event.charactersIgnoringModifiers();
            if held != NSEventModifierFlags::Command || self.is_picking() {
                return Bool::NO;
            }
            match key.map(|key| key.to_string().to_lowercase()).as_deref() {
                Some("a") => {
                    self.select(Some(PixelRect::whole(self.ivars().pixels)));
                    self.point_at((-1.0, -1.0));
                    self.selected();
                }
                Some("c") => self.finish_with(Outcome::Copy),
                Some("s") => self.finish_with(Outcome::Save),
                Some("e") => self.finish_with(Outcome::Edit),
                Some("p") => self.finish_with(Outcome::Pin),
                Some("l") => self.finish_with(Outcome::Scroll),
                Some("r") => self.finish_with(Outcome::Record),
                _ => return Bool::NO,
            }
            Bool::YES
        }
    }

    unsafe impl NSObjectProtocol for View {}
);

impl View {
    fn new(mtm: MainThreadMarker, shot: Shot, options: Options, done: Done) -> Retained<Self> {
        let size = shot.frame.size;
        let picture = CALayer::new();
        let image: &AnyObject = shot.image.as_ref();
        // SAFETY: a CGImage is a documented value for `contents`.
        unsafe { picture.setContents(Some(image)) };
        picture.setContentsScale(shot.scale);
        let layers = Layers::new(&picture, image, &shot, options);

        let state = ViewState {
            size: (size.width, size.height),
            pixels: shot.pixels(),
            shot,
            highlights: Cell::new(options.highlight_windows && !options.then.looks_at_pixels()),
            magnifies: Cell::new(options.magnifier || options.then.looks_at_pixels()),
            options,
            press: Cell::new(Press::Up),
            pointer: Cell::new((-1.0, -1.0)),
            holds_space: Cell::new(false),
            selection: Cell::new(None),
            room: Cell::new(None),
            parts: RefCell::default(),
            layers,
            label_text: RefCell::default(),
            buttons: NSView::initWithFrame(NSView::alloc(mtm), NSRect::default()),
            done,
        };
        // SAFETY: this is NSView's designated initializer.
        let view: Retained<Self> = unsafe {
            msg_send![
                super(Self::alloc(mtm).set_ivars(state)),
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), size),
            ]
        };
        // Setting the layer first means the view shows it as is and never draws by itself.
        view.setLayer(Some(&picture));
        view.setWantsLayer(true);
        view.setAccessibilityElement(true);
        view.setAccessibilityLabel(Some(&NSString::from_str(match options.then {
            Then::Color => "Frozen screen. Click to copy the color under the pointer.",
            Then::Measure => {
                "Frozen screen. Click to copy the size of what is under the pointer, or drag over something."
            }
            _ => {
                "Frozen screen. Drag to select an area, or click a window. With Option, click a part of it."
            }
        })));
        // SAFETY: the owner is the view itself and handles mouse movement.
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                view.bounds(),
                NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveAlways,
                Some(&view),
                None,
            )
        };
        view.addTrackingArea(&tracking);
        view.add_buttons(mtm);
        view.select(None);
        // Mouse movement may not come for a while, so show what is under the pointer now.
        let pointer = NSEvent::mouseLocation();
        let frame = view.ivars().shot.frame;
        view.point_at((
            pointer.x - frame.origin.x,
            frame.origin.y + frame.size.height - pointer.y,
        ));
        view
    }

    fn add_buttons(&self, mtm: MainThreadMarker) {
        const GAP: f64 = 6.0;
        let bar = &self.ivars().buttons;
        let mut x = GAP;
        let mut height: f64 = 0.0;
        /// Title, symbol, keys, and what pressing it does.
        type Button = (&'static str, &'static str, &'static str, fn(&View));
        let buttons: [Button; 7] = [
            ("Copy", "doc.on.doc", "Return or ⌘C", |view| {
                view.finish_with(Outcome::Copy)
            }),
            ("Save", "square.and.arrow.down", "⌘S", |view| {
                view.finish_with(Outcome::Save)
            }),
            ("Edit", "pencil", "⌘E", |view| {
                view.finish_with(Outcome::Edit)
            }),
            ("Pin", "pin", "⌘P", |view| view.finish_with(Outcome::Pin)),
            ("Scroll", "arrow.down.to.line", "⌘L", |view| {
                view.finish_with(Outcome::Scroll)
            }),
            ("Record", "record.circle", "⌘R", |view| {
                view.finish_with(Outcome::Record)
            }),
            ("Cancel", "xmark", "Esc", |view| {
                view.finish(Outcome::Cancel)
            }),
        ];
        for (title, symbol, keys, press) in buttons {
            let options = self.ivars().options;
            if title == "Record" && !options.can_record || title == "Scroll" && !options.can_scroll
            {
                continue;
            }
            // An icon alone needs its name in the tooltip.
            let icon = self.ivars().options.icon_buttons.then_some(symbol);
            let help = match icon {
                Some(_) => format!("{title}  {keys}"),
                None => keys.to_owned(),
            };
            let view = Weak::from(self);
            let button = PushButton::new(mtm, title, icon, &help, title == "Copy", move || {
                if let Some(view) = view.load() {
                    press(&view);
                }
            });
            button.setFrameOrigin(NSPoint::new(x, GAP));
            let size = button.frame().size;
            x += size.width + GAP;
            height = height.max(size.height);
            bar.addSubview(&button);
        }
        bar.setFrameSize(NSSize::new(x, height + GAP * 2.0));
        bar.setWantsLayer(true);
        if let Some(layer) = bar.layer() {
            layer.setBackgroundColor(Some(&NSColor::windowBackgroundColor().CGColor()));
            layer.setCornerRadius(14.0);
        }
        bar.setHidden(true);
    }

    fn location(&self, event: &NSEvent) -> (f64, f64) {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        (point.x, point.y)
    }

    fn finish(&self, outcome: Outcome) {
        (self.ivars().done)(self.mtm(), outcome);
    }

    /// Whether a click is about the pixel under the pointer, not about a window.
    fn is_picking(&self) -> bool {
        self.ivars().options.then.looks_at_pixels()
    }

    /// Copies the color under the pointer, or the size of what is there.
    fn pick(&self) {
        let state = self.ivars();
        if state.options.then == Then::Measure {
            let area = state.selection.get().or(state.room.get());
            return area.map_or((), |area| self.finish(Outcome::Measure(area)));
        }
        if let Some((color, _)) = self.color_at(self.ivars().pointer.get()) {
            self.finish(Outcome::Color(color));
        }
    }

    /// The size of an area as it is shown.
    fn size_of(&self, area: PixelRect) -> String {
        match self.ivars().options.then {
            Then::Measure => size_text(area, self.ivars().options.ruler_scale),
            _ => area.label(),
        }
    }

    /// Something is selected. A shortcut may already say what to do with it.
    fn selected(&self) {
        self.finish_with(match self.ivars().options.then {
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

    /// Keys without Command.
    fn letter(&self, event: &NSEvent) {
        let state = self.ivars();
        let held = event.modifierFlags();
        let others = NSEventModifierFlags::Command
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option;
        if held.intersects(others) || !matches!(state.press.get(), Press::Up) {
            return;
        }
        let key = event.charactersIgnoringModifiers();
        match key.map(|key| key.to_string().to_lowercase()).as_deref() {
            Some("c") => self.pick(),
            _ if self.is_picking() => {}
            Some("r") => {
                if let Some(last) = state.options.last {
                    self.select(Some(last));
                    self.point_at(state.pointer.get());
                    self.selected();
                }
            }
            Some("w") => self.switch(Switch::HighlightWindows, &state.highlights),
            Some("m") => self.switch(Switch::Magnifier, &state.magnifies),
            _ => {}
        }
    }

    fn switch(&self, which: Switch, now: &Cell<bool>) {
        now.set(!now.get());
        self.point_at(self.ivars().pointer.get());
        self.finish(Outcome::Switched(which, now.get()));
    }

    /// The color under a point of the screen, and which pixel that is.
    fn color_at(&self, at: (f64, f64)) -> Option<(Color, (u32, u32))> {
        let state = self.ivars();
        let pixel = |at: f64, side: u32| {
            let at = (at * state.shot.scale).floor();
            (0.0..f64::from(side)).contains(&at).then_some(at as u32)
        };
        let (x, y) = (pixel(at.0, state.pixels.0)?, pixel(at.1, state.pixels.1)?);
        let one = PixelRect {
            x,
            y,
            width: 1,
            height: 1,
        };
        let picture = state.shot.part(one).ok()?;
        let [r, g, b, _] = picture.rgba().first_chunk().copied()?;
        Some(([r, g, b], (x, y)))
    }

    /// Does nothing while nothing is selected.
    fn finish_with(&self, outcome: fn(PixelRect) -> Outcome) {
        let options = self.ivars().options;
        let Some(area) = self.ivars().selection.get() else {
            return;
        };
        let outcome = outcome(area);
        // The keys belong to different tools, too.
        let is_possible = match (outcome, options.then) {
            (Outcome::Text(_), then) => then == Then::Text,
            (Outcome::Measure(_), then) => then == Then::Measure,
            (_, Then::Text | Then::Measure) => false,
            (Outcome::Record(_), _) => options.can_record,
            (Outcome::Scroll(_), then) => options.can_scroll && then != Then::Record,
            (_, then) => then != Then::Record,
        };
        if is_possible {
            self.finish(outcome);
        }
    }

    /// Moves the selection by 1 pixel, or 10 with Shift. With Option, changes its size. While a color
    /// is picked, moves the pixel that is looked at.
    fn arrow(&self, event: &NSEvent, x: i32, y: i32) {
        let state = self.ivars();
        let held = event.modifierFlags();
        let step = if held.contains(NSEventModifierFlags::Shift) {
            10
        } else {
            1
        };
        if self.is_picking() {
            let by = |by: i32| f64::from(by * step) / state.shot.scale;
            let at = state.pointer.get();
            let at = selection::nudged(at, (by(x), by(y)), state.size, state.shot.scale);
            return self.point_at(at);
        }
        let Some(area) = state.selection.get() else {
            return;
        };
        let area = if held.contains(NSEventModifierFlags::Option) {
            area.resized(x * step, y * step, state.pixels)
        } else {
            area.moved(x * step, y * step, state.pixels)
        };
        self.select(Some(area));
    }

    fn select(&self, area: Option<PixelRect>) {
        let state = self.ivars();
        let layers = &state.layers;
        state.selection.set(area);

        without_animation(|| {
            // With nothing selected, the area below an empty rectangle is the whole screen.
            let points = area.map_or(PointRect::default(), |area| {
                area.to_points(state.shot.scale)
            });
            let around = selection::surroundings(points, state.size);
            for (layer, rect) in layers.dim.iter().zip(around) {
                // Pixels are shown as they are.
                layer.setHidden(self.is_picking());
                layer.setFrame(frame(rect));
            }
            layers.border.setHidden(area.is_none());
            layers.label.setHidden(area.is_none());
            layers.hint.setHidden(area.is_some());
            let choosing = area.is_none() || matches!(state.press.get(), Press::Drag(_));
            state.buttons.setHidden(choosing);
            if let Some(area) = area {
                // The border sits outside the selection so it hides none of it.
                layers.border.setFrame(frame(points.grown(1.0)));
                self.place_label(area, points);
                self.place_buttons(points);
            }
        });
    }

    fn place_label(&self, area: PixelRect, points: PointRect) {
        let state = self.ivars();
        let text = self.size_of(area);
        if *state.label_text.borrow() != text {
            set_text(&state.layers.label, &text);
            *state.label_text.borrow_mut() = text;
        }
        let size = (
            text_width(&state.label_text.borrow(), &state.layers.font) + 12.0,
            LABEL_HEIGHT,
        );
        let (x, y) = selection::label_origin(points, size, state.size);
        state.layers.label.setFrame(frame(PointRect {
            x: x.round(),
            y: y.round(),
            width: size.0,
            height: size.1,
        }));
    }

    fn place_buttons(&self, points: PointRect) {
        let state = self.ivars();
        let size = state.buttons.frame().size;
        let above = LABEL_HEIGHT + LABEL_GAP;
        let (x, y) =
            selection::buttons_origin(points, (size.width, size.height), above, state.size);
        // The buttons' parent counts from the bottom.
        let y = state.size.1 - y - size.height;
        state
            .buttons
            .setFrameOrigin(NSPoint::new(x.round(), y.round()));
    }

    /// Shows the window and the pixels under the pointer.
    fn point_at(&self, at: (f64, f64)) {
        let state = self.ivars();
        let layers = &state.layers;
        state.pointer.set(at);
        let on_screen = (0.0..state.size.0).contains(&at.0) && (0.0..state.size.1).contains(&at.1);
        let dragging = matches!(state.press.get(), Press::Drag(_));
        let choosing = state.selection.get().is_none() || dragging;

        let window = (state.highlights.get() && on_screen && choosing && !dragging)
            .then(|| selection::topmost(&state.shot.windows, at))
            .flatten();
        let part = (on_screen && choosing && !dragging).then(|| self.part_at(at));
        let part = part.flatten().map(|part| part.to_points(state.shot.scale));
        let window = part.or(window);
        let magnify = state.magnifies.get() && on_screen && choosing;
        let room = state.options.then == Then::Measure && on_screen && !dragging;
        let room = room.then(|| self.room_at(at)).flatten();
        state.room.set(room.map(|(room, _)| room));
        without_animation(|| {
            layers.window.setHidden(window.is_none());
            if let Some(window) = window {
                layers.window.setFrame(frame(window));
            }
            for (n, line) in layers.ruler.iter().enumerate() {
                line.setHidden(room.is_none());
                if let Some((_, lines)) = room {
                    line.setFrame(frame(lines[n].to_points(state.shot.scale)));
                }
            }
            layers.magnifier.setHidden(!magnify);
            if magnify {
                self.magnify(at);
            }
        });
    }

    /// The room around a point, and the lines that show it.
    fn room_at(&self, at: (f64, f64)) -> Option<(PixelRect, [PixelRect; 6])> {
        let state = self.ivars();
        let (scale, pixels) = (state.shot.scale, state.pixels);
        let pixel = ((at.0 * scale) as u32, (at.1 * scale) as u32);
        let room = ruler::room_at(pixel, pixels, |area| state.shot.part(area).ok())?;
        Some((room, ruler::lines(room, pixel, scale, pixels)))
    }

    /// The part of a window that a click would take, if Option is down.
    fn part_at(&self, at: (f64, f64)) -> Option<PixelRect> {
        /// In points.
        const LEAST: f64 = 24.0;
        let state = self.ivars();
        let mut parts = state.parts.borrow_mut();
        if !parts.is_on {
            return None;
        }
        let scale = state.shot.scale;
        let window = selection::topmost(&state.shot.windows, at)?;
        let window = PixelRect::from_points(window, scale, state.pixels)?;
        if parts.window.as_ref().is_none_or(|(old, _)| *old != window) {
            parts.window = Some((window, state.shot.part(window).ok()?));
            parts.found.clear();
        }
        let pixel = ((at.0 * scale) as u32, (at.1 * scale) as u32);
        // Nothing can be new inside the smallest part.
        if parts.found.last().is_none_or(|part| !part.has(pixel)) {
            let picture = &parts.window.as_ref()?.1;
            let inside = (
                pixel.0.saturating_sub(window.x),
                pixel.1.saturating_sub(window.y),
            );
            let found = parts_at(picture, inside, (LEAST * scale) as u32);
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
        let mut parts = self.ivars().parts.borrow_mut();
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
            self.point_at(self.ivars().pointer.get());
        }
    }

    fn magnify(&self, at: (f64, f64)) {
        let state = self.ivars();
        let layers = &state.layers;
        let Some((color, (x, y))) = self.color_at(at) else {
            return;
        };
        let pixel = (f64::from(x), f64::from(y));
        let side = (MAGNIFIER_SIDE, MAGNIFIER_SIDE + LABEL_HEIGHT);
        let (x, y) = selection::magnifier_origin(at, side, state.size);
        layers.magnifier.setFrame(frame(PointRect {
            x: x.round(),
            y: y.round(),
            width: side.0,
            height: side.1,
        }));
        // The whole picture, enlarged, and moved so that the pixel is in the middle.
        let half = (MAGNIFIER_PIXELS - 1.0) / 2.0;
        layers.magnified.setFrame(frame(PointRect {
            x: (half - pixel.0) * MAGNIFIER_ZOOM,
            y: (half - pixel.1) * MAGNIFIER_ZOOM,
            width: f64::from(state.pixels.0) * MAGNIFIER_ZOOM,
            height: f64::from(state.pixels.1) * MAGNIFIER_ZOOM,
        }));
        let measured = (state.options.then == Then::Measure)
            .then(|| state.selection.get().or(state.room.get()))
            .flatten();
        let text = match measured {
            Some(area) => self.size_of(area),
            None => state.options.colors.write_short(color),
        };
        set_text(&layers.color, &text);
    }
}

impl Layers {
    fn new(picture: &CALayer, image: &AnyObject, shot: &Shot, options: Options) -> Self {
        let white = CGColor::new_srgb(1.0, 1.0, 1.0, 1.0);
        let dark = CGColor::new_srgb(0.0, 0.0, 0.0, 0.75);
        let red = CGColor::new_srgb(1.0, 0.2, 0.2, 1.0);
        let font = NSFont::monospacedDigitSystemFontOfSize_weight(LABEL_FONT_SIZE, 0.0);
        let text = || {
            let layer = CATextLayer::new();
            layer.setBackgroundColor(Some(&dark));
            layer.setForegroundColor(Some(&white));
            layer.setContentsScale(shot.scale);
            // SAFETY: the constant is provided by the system. An NSFont is also a Core Text
            // font, one of the documented types for `font`.
            unsafe {
                layer.setAlignmentMode(kCAAlignmentCenter);
                let font: &CFType = &*Retained::as_ptr(&font).cast();
                layer.setFont(Some(font));
            }
            layer.setFontSize(LABEL_FONT_SIZE);
            layer
        };

        let shade = CGColor::new_srgb(0.0, 0.0, 0.0, 0.4);
        let dim = std::array::from_fn(|_| {
            let layer = CALayer::new();
            layer.setBackgroundColor(Some(&shade));
            picture.addSublayer(&layer);
            layer
        });

        let window = CALayer::new();
        let [r, g, b] = fractions(ACCENT);
        window.setBackgroundColor(Some(&CGColor::new_srgb(r, g, b, 0.22)));
        window.setBorderColor(Some(&CGColor::new_srgb(r, g, b, 1.0)));
        window.setBorderWidth(2.0);
        window.setHidden(true);
        picture.addSublayer(&window);

        let border = CALayer::new();
        // White could not be seen on a screen that is not darker.
        border.setBorderColor(Some(match options.then {
            Then::Measure => &red,
            _ => &white,
        }));
        border.setBorderWidth(1.0);
        picture.addSublayer(&border);
        let ruler = std::array::from_fn(|_| {
            let layer = CALayer::new();
            layer.setBackgroundColor(Some(&red));
            layer.setHidden(true);
            picture.addSublayer(&layer);
            layer
        });

        let label = text();
        label.setCornerRadius(4.0);
        picture.addSublayer(&label);

        // Says what works here, until something is selected.
        let hint = text();
        let mut words = String::from(match options.then {
            Then::Record => "To record, drag, or click a window        ⌥  part of it",
            Then::Text => "To copy text, drag, or click a window        ⌥  part of it",
            Then::Color => {
                "Click a color to copy it        ← ↑ ↓ →  by one pixel        Esc  ends it"
            }
            Then::Measure => {
                "Point at something and click, or drag over it        ← ↑ ↓ →  by one pixel        Esc  ends it"
            }
            _ => "Drag, or click a window        ⌥  part of it",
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
        set_text(&hint, &words);
        let size = shot.frame.size;
        let width = text_width(&words, &font) + 24.0;
        hint.setCornerRadius(6.0);
        hint.setFrame(frame(PointRect {
            x: ((size.width - width) / 2.0).round(),
            y: size.height - LABEL_HEIGHT - 28.0,
            width,
            height: LABEL_HEIGHT,
        }));
        picture.addSublayer(&hint);

        let magnifier = CALayer::new();
        magnifier.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 1.0)));
        magnifier.setMasksToBounds(true);
        magnifier.setCornerRadius(8.0);
        magnifier.setBorderColor(Some(&white));
        magnifier.setBorderWidth(1.0);
        magnifier.setHidden(true);
        let magnified = CALayer::new();
        // SAFETY: a CGImage is a documented value for `contents`, and the filter is a
        // constant of the system.
        unsafe {
            magnified.setContents(Some(image));
            magnified.setMagnificationFilter(kCAFilterNearest);
        }
        magnifier.addSublayer(&magnified);
        let middle = CALayer::new();
        let half = (MAGNIFIER_PIXELS - 1.0) / 2.0 * MAGNIFIER_ZOOM;
        middle.setFrame(frame(
            PointRect {
                x: half,
                y: half,
                width: MAGNIFIER_ZOOM,
                height: MAGNIFIER_ZOOM,
            }
            .grown(1.0),
        ));
        middle.setBorderColor(Some(&red));
        middle.setBorderWidth(1.0);
        magnifier.addSublayer(&middle);
        let color = text();
        color.setFrame(frame(PointRect {
            x: 0.0,
            y: MAGNIFIER_SIDE,
            width: MAGNIFIER_SIDE,
            height: LABEL_HEIGHT,
        }));
        magnifier.addSublayer(&color);
        picture.addSublayer(&magnifier);

        Self {
            dim,
            border,
            label,
            ruler,
            font,
            hint,
            window,
            magnifier,
            magnified,
            color,
        }
    }
}

fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

/// The view is flipped, and AppKit flips its layer to match, so both count down from the top.
fn frame(rect: PointRect) -> CGRect {
    CGRect {
        origin: CGPoint {
            x: rect.x,
            y: rect.y,
        },
        size: CGSize {
            width: rect.width,
            height: rect.height,
        },
    }
}

fn set_text(layer: &CATextLayer, text: &str) {
    // SAFETY: an NSString is a documented value for `string`.
    unsafe { layer.setString(Some(&NSString::from_str(text))) };
}

fn text_width(text: &str, font: &NSFont) -> f64 {
    let font: &AnyObject = font;
    // SAFETY: the attribute name comes from the system and takes an NSFont.
    let text = unsafe {
        let attributes = NSDictionary::from_slices(&[NSFontAttributeName], &[font]);
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            Some(&attributes),
        )
    };
    // SAFETY: AppKit adds `size` to attributed strings.
    let size: CGSize = unsafe { msg_send![&text, size] };
    size.width.ceil()
}
