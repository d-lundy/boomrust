//! Covers every display while the user selects.

use std::time::{Duration, Instant};

use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::{self, WlCompositor},
        wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        wl_pointer::{self, Axis, ButtonState, WlPointer},
        wl_seat::{self, Capability, WlSeat},
        wl_shm::Format,
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols::{
    wp::viewporter::client::{
        wp_viewport::{self, WpViewport},
        wp_viewporter::{self, WpViewporter},
    },
    xdg::{
        activation::v1::client::xdg_activation_v1::{self, XdgActivationV1},
        shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::{self, XdgToplevel},
            xdg_wm_base::{self, XdgWmBase},
        },
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{self, Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};
use xkbcommon::xkb;

use super::{ONCE, Picture, Wayland, failed, silent};
use crate::{
    core::geometry::Area,
    platform::linux::{
        bus::APP_ID,
        capture_screen::{CaptureScreen, Event, Held, Key},
        keyboard,
        select::Stage,
    },
};

/// The desktop's own numbers for the mouse buttons.
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
/// Desktops ask for the next picture when they have shown the last one. If one forgets that, this
/// is long enough.
const LONGEST_FRAME: Duration = Duration::from_millis(100);

/// What the mouse and the keyboard did, and what the desktop wants from the windows.
#[derive(Default)]
pub struct State {
    /// The windows, in the order of the displays.
    pub surfaces: Vec<Look>,
    events: Vec<(usize, Event)>,
    seat: Seat,
}

#[derive(Default)]
pub struct Look {
    surface: Option<WlSurface>,
    /// The desktop has said how large it is.
    pub size: Option<(i32, i32)>,
    /// A picture is on its way to the screen since then.
    busy_since: Option<Instant>,
    /// Which pictures the desktop reads right now.
    in_use: [bool; 2],
    pub is_closed: bool,
}

impl Look {
    pub fn of(surface: WlSurface) -> Self {
        Self {
            surface: Some(surface),
            ..Self::default()
        }
    }
}

#[derive(Default)]
struct Seat {
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    /// The windows with the pointer and with the keyboard.
    pointed: Option<usize>,
    focused: Option<usize>,
    /// The number of the last event that brought the pointer.
    arrived: Option<u32>,
    keys: Option<xkb::State>,
    /// Milliseconds before a held key repeats itself, and between repetitions.
    repeat: Option<(u64, u64)>,
    repeating: Option<(u32, Event, Instant)>,
}

/// One window.
struct Sheet {
    surface: WlSurface,
    viewport: WpViewport,
    role: Role,
    pictures: [Picture; 2],
    /// What each picture does not show yet.
    stale: [Vec<Area>; 2],
    /// Something has changed since the desktop got the last picture.
    is_behind: bool,
}

enum Role {
    Layer(ZwlrLayerSurfaceV1),
    Window(XdgSurface, XdgToplevel),
}

pub struct Cover {
    wayland: Wayland,
    sheets: Vec<Sheet>,
    /// A cross with a dark outline.
    cross: Option<(WlSurface, Picture)>,
}

impl Cover {
    pub fn new(wayland: Wayland) -> Self {
        Self {
            wayland,
            sheets: Vec::new(),
            cross: None,
        }
    }

    fn add(&mut self, at: usize, screen: &CaptureScreen) -> Result<(), String> {
        let wayland = &self.wayland;
        let handle = wayland.queue.handle();
        let globals = &wayland.globals;
        let compositor: WlCompositor = globals.bind(&handle, 4..=5, ()).map_err(failed)?;
        let viewporter: WpViewporter = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| "This desktop is too old for boomrust.")?;
        let surface = compositor.create_surface(&handle, at);
        let viewport = viewporter.get_viewport(&surface, &handle, ());
        let output = &wayland.state.outputs[at].proxy;
        let layers: Result<ZwlrLayerShellV1, _> = globals.bind(&handle, 1..=4, ());
        let role = if let Ok(layers) = layers {
            let layer = layers.get_layer_surface(
                &surface,
                Some(output),
                Layer::Overlay,
                "boomrust".into(),
                &handle,
                at,
            );
            layer.set_anchor(Anchor::all());
            // Over panels too.
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            Role::Layer(layer)
        } else {
            let shell: XdgWmBase = globals.bind(&handle, 1..=5, ()).map_err(failed)?;
            let window = shell.get_xdg_surface(&surface, &handle, at);
            let top = window.get_toplevel(&handle, at);
            top.set_app_id(APP_ID.into());
            top.set_title("boomrust".into());
            top.set_fullscreen(Some(output));
            // The shortcut that started this capture may bring the keyboard along.
            if let Ok(token) = std::env::var("XDG_ACTIVATION_TOKEN")
                && let Ok(activation) = globals.bind::<XdgActivationV1, _, _>(&handle, 1..=1, ())
            {
                activation.activate(token, &surface);
            }
            Role::Window(window, top)
        };
        surface.commit();
        let picture = &screen.shot().picture;
        let all = picture.area();
        let picture = |n: usize| {
            wayland.picture(
                picture.size(),
                picture.width as u32,
                Format::Xrgb8888,
                (at, n),
            )
        };
        self.sheets.push(Sheet {
            surface: surface.clone(),
            viewport,
            role,
            pictures: [picture(0)?, picture(1)?],
            stale: [vec![all], vec![all]],
            is_behind: true,
        });
        self.wayland.state.cover.surfaces.push(Look::of(surface));
        Ok(())
    }

    /// Shows what has changed, on every display that is ready for it.
    fn paint(&mut self, screens: &mut [CaptureScreen]) {
        let handle = self.wayland.queue.handle();
        let looks = &mut self.wayland.state.cover.surfaces;
        for (at, ((sheet, look), screen)) in
            self.sheets.iter_mut().zip(looks).zip(screens).enumerate()
        {
            let changes = screen.changes();
            sheet.is_behind |= !changes.is_empty();
            for stale in &mut sheet.stale {
                stale.extend(&changes);
            }
            let is_busy = look.busy_since.is_some_and(|t| t.elapsed() < LONGEST_FRAME);
            let free = look.in_use.iter().position(|in_use| !in_use);
            let (Some((width, height)), false, Some(n)) = (look.size, is_busy, free) else {
                continue;
            };
            if !std::mem::take(&mut sheet.is_behind) {
                continue;
            }
            let picture = &mut sheet.pictures[n];
            let mut frame = crate::platform::canvas::Frame {
                width: screen.shot().picture.width,
                height: screen.shot().picture.height,
                pixels: picture.memory.pixels(),
            };
            sheet.surface.attach(Some(&picture.buffer), 0, 0);
            for area in sheet.stale[n].drain(..) {
                screen.draw(&mut frame, area);
                let (width, height) = (area.width() as i32, area.height() as i32);
                sheet
                    .surface
                    .damage_buffer(area.left, area.top, width, height);
            }
            sheet.viewport.set_destination(width, height);
            sheet.surface.frame(&handle, at);
            sheet.surface.commit();
            look.in_use[n] = true;
            look.busy_since = Some(Instant::now());
        }
    }
}

/// How large the cross is, and how long its arms are.
const CROSS: i32 = 25;

impl Cover {
    /// Few desktops have a cross that is easy to see on every picture.
    fn draw_cross(&mut self) -> Result<(), String> {
        let handle = self.wayland.queue.handle();
        let side = CROSS as u32;
        let mut picture = self
            .wayland
            .picture((side, side), side, Format::Argb8888, ONCE)?;
        for (n, pixel) in (0..).zip(picture.memory.pixels()) {
            let from_middle = |at: i32| (at - CROSS / 2).abs();
            let (x, y) = (from_middle(n % CROSS), from_middle(n / CROSS));
            *pixel = match (x.min(y), x.max(y)) {
                (0, 0..12) => 0xffff_ffff,
                (0..2, _) => 0xc000_0000,
                _ => 0,
            };
        }
        let compositor: WlCompositor = self
            .wayland
            .globals
            .bind(&handle, 4..=5, ())
            .map_err(failed)?;
        let surface = compositor.create_surface(&handle, usize::MAX);
        surface.attach(Some(&picture.buffer), 0, 0);
        surface.damage_buffer(0, 0, CROSS, CROSS);
        surface.commit();
        self.cross = Some((surface, picture));
        Ok(())
    }

    /// Gives the screens what has happened.
    fn pass_on(&mut self, screens: &mut [CaptureScreen]) {
        let state = &mut self.wayland.state.cover;
        if let Some(number) = state.seat.arrived.take()
            && let (Some(pointer), Some((cross, _))) = (&state.seat.pointer, &self.cross)
        {
            pointer.set_cursor(number, Some(cross), CROSS / 2, CROSS / 2);
        }
        state.repeat_key();
        for (at, event) in std::mem::take(&mut state.events) {
            // Keys belong to the display where the user has selected something.
            let is_key = matches!(event, Event::KeyDown(..) | Event::KeyUp(_));
            let chosen = screens.iter().position(|s| s.selection().is_some());
            let at = if is_key { chosen.unwrap_or(at) } else { at };
            if matches!(event, Event::LeftDown) {
                for (other, screen) in screens.iter_mut().enumerate() {
                    if other != at {
                        screen.forget_selection();
                    }
                }
            }
            let Some(screen) = screens.get_mut(at) else {
                continue;
            };
            let size = state.surfaces.get(at).and_then(|look| look.size);
            screen.handle(match (event, size) {
                // The picture can have more pixels than the display has units.
                (Event::PointerMoved(x, y), Some((width, height))) => {
                    let picture = &screen.shot().picture;
                    let across = f64::from(picture.width) / f64::from(width.max(1));
                    let down = f64::from(picture.height) / f64::from(height.max(1));
                    Event::PointerMoved(x * across, y * down)
                }
                (event, _) => event,
            });
        }
    }
}

impl Stage for Cover {
    fn open(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String> {
        let handle = self.wayland.queue.handle();
        if self.wayland.state.cover.seat.seat.is_none() {
            let seat: WlSeat = self
                .wayland
                .globals
                .bind(&handle, 1..=7, ())
                .map_err(|_| "There is no mouse and no keyboard.")?;
            self.wayland.state.cover.seat.seat = Some(seat);
            self.draw_cross()?;
        }
        for (at, screen) in screens.iter().enumerate() {
            self.add(at, screen)?;
        }
        self.wayland.wait_for(|state| {
            let mut looks = state.cover.surfaces.iter();
            looks.all(|look| look.size.is_some() || look.is_closed)
        })?;
        self.paint(screens);
        self.wayland.queue.flush().map_err(failed)
    }

    fn next(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String> {
        let state = &self.wayland.state.cover;
        let frames = self.sheets.iter().zip(&state.surfaces);
        let waits = frames.filter_map(|(sheet, look)| {
            let since = look.busy_since.filter(|_| sheet.is_behind)?;
            Some(since + LONGEST_FRAME)
        });
        let until = waits
            .chain(state.seat.repeating.map(|(.., time)| time))
            .min();
        self.wayland.wait_until(until)?;
        // A display that was unplugged, or a desktop that wants its screen back.
        if self
            .wayland
            .state
            .cover
            .surfaces
            .iter()
            .any(|look| look.is_closed)
        {
            return Err("The desktop closed the capture screen.".into());
        }
        self.pass_on(screens);
        self.paint(screens);
        self.wayland.queue.flush().map_err(failed)
    }

    fn close(&mut self) {
        for sheet in self.sheets.drain(..) {
            sheet.viewport.destroy();
            match sheet.role {
                Role::Layer(layer) => layer.destroy(),
                Role::Window(window, top) => {
                    top.destroy();
                    window.destroy();
                }
            }
            sheet.surface.destroy();
        }
        let cover = &mut self.wayland.state.cover;
        cover.surfaces.clear();
        cover.events.clear();
        (cover.seat.pointed, cover.seat.focused, cover.seat.repeating) = (None, None, None);
        // The next picture of the screen must not show it any more.
        let _ = self.wayland.wait();
    }
}

impl State {
    fn at(&self, surface: &WlSurface) -> Option<usize> {
        let mut looks = self.surfaces.iter();
        looks.position(|look| look.surface.as_ref() == Some(surface))
    }

    fn pointer_did(&mut self, event: Event) {
        self.events.extend(self.seat.pointed.map(|at| (at, event)));
    }

    /// Where the pointer is, because that is the display the user looks at.
    fn key_did(&mut self, event: Event) {
        let at = self.seat.pointed.or(self.seat.focused);
        self.events.extend(at.map(|at| (at, event)));
    }

    /// The program itself has to repeat a key that is held.
    fn repeat_key(&mut self) {
        let Some((_, between)) = self.seat.repeat else {
            return;
        };
        if let Some((_, event, time)) = &mut self.seat.repeating
            && *time <= Instant::now()
        {
            *time = Instant::now() + Duration::from_millis(between);
            let event = *event;
            self.key_did(event);
        }
    }

    fn key(&mut self, place: u32, is_down: bool) {
        let Some(keys) = &self.seat.keys else {
            return;
        };
        // The keyboard maps count eight more than Linux.
        let symbol = keys.key_get_one_sym(xkb::Keycode::new(place + 8)).raw();
        let has = |name| keys.mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE);
        let held = Held {
            control: has(xkb::MOD_NAME_CTRL),
            option: has(xkb::MOD_NAME_ALT),
            shift: has(xkb::MOD_NAME_SHIFT),
        };
        if !is_down && self.seat.repeating.is_some_and(|(key, ..)| key == place) {
            self.seat.repeating = None;
        }
        let Some(key) = keyboard::on_capture_screen(symbol, place) else {
            return;
        };
        if !is_down {
            return self.key_did(Event::KeyUp(key));
        }
        let event = Event::KeyDown(key, held);
        let repeats = matches!(key, Key::Left | Key::Right | Key::Up | Key::Down);
        self.seat.repeating = self.seat.repeat.filter(|_| repeats).map(|(before, _)| {
            let time = Instant::now() + Duration::from_millis(before);
            (place, event, time)
        });
        self.key_did(event);
    }
}

impl Dispatch<WlSeat, ()> for super::State {
    fn event(
        state: &mut Self,
        proxy: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            let seat = &mut state.cover.seat;
            // They can come and go, for example with a cable.
            if !has.contains(Capability::Pointer) {
                seat.pointer = None;
            } else if seat.pointer.is_none() {
                seat.pointer = Some(proxy.get_pointer(handle, ()));
            }
            if !has.contains(Capability::Keyboard) {
                (seat.keyboard, seat.repeating) = (None, None);
            } else if seat.keyboard.is_none() {
                seat.keyboard = Some(proxy.get_keyboard(handle, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for super::State {
    fn event(
        state: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        /// How far one step of a mouse wheel goes.
        const STEP: f64 = 15.0;
        let state = &mut state.cover;
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.seat.arrived = Some(serial);
                state.seat.pointed = state.at(&surface);
                state.pointer_did(Event::PointerMoved(surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => {
                state.pointer_did(Event::PointerLeft);
                state.seat.pointed = None;
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                // Only the last of several movements counts.
                if let Some((_, Event::PointerMoved(..))) = state.events.last() {
                    state.events.pop();
                }
                state.pointer_did(Event::PointerMoved(surface_x, surface_y));
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(now),
                ..
            } => match (button, now) {
                (LEFT, ButtonState::Pressed) => state.pointer_did(Event::LeftDown),
                (LEFT, ButtonState::Released) => state.pointer_did(Event::LeftUp),
                (RIGHT, ButtonState::Pressed) => state.pointer_did(Event::RightDown),
                _ => {}
            },
            wl_pointer::Event::Axis {
                axis: WEnum::Value(Axis::VerticalScroll),
                value,
                ..
            } => state.pointer_did(Event::Scrolled(-value / STEP)),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for super::State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let state = &mut state.cover;
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
                // SAFETY: the desktop gives a file of this size, and does not change it.
                let map = unsafe {
                    xkb::Keymap::new_from_fd(
                        &context,
                        fd,
                        size as usize,
                        xkb::KEYMAP_FORMAT_TEXT_V1,
                        xkb::KEYMAP_COMPILE_NO_FLAGS,
                    )
                };
                state.seat.keys = map.ok().flatten().map(|map| xkb::State::new(&map));
            }
            wl_keyboard::Event::Enter { surface, .. } => state.seat.focused = state.at(&surface),
            wl_keyboard::Event::Leave { .. } => {
                (state.seat.focused, state.seat.repeating) = (None, None);
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(now),
                ..
            } => match now {
                KeyState::Pressed => state.key(key, true),
                KeyState::Released => state.key(key, false),
                _ => {}
            },
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(keys) = &mut state.seat.keys {
                    keys.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                let (rate, delay) = (rate.max(0) as u64, delay.max(0) as u64);
                state.seat.repeat = (rate > 0).then(|| (delay, (1000 / rate.max(1)).max(1)));
            }
            _ => {}
        }
    }
}

/// The number is the place in the list, on this and the next ones.
impl Dispatch<ZwlrLayerSurfaceV1, usize> for super::State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let look = state.cover.surfaces.get_mut(*at);
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer.ack_configure(serial);
                if let Some(look) = look {
                    look.size = Some((width as i32, height as i32));
                }
            }
            zwlr_layer_surface_v1::Event::Closed => {
                if let Some(look) = look {
                    look.is_closed = true;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgSurface, usize> for super::State {
    fn event(
        _: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        _: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
        }
    }
}

impl Dispatch<XdgToplevel, usize> for super::State {
    fn event(
        state: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(look) = state.cover.surfaces.get_mut(*at) else {
            return;
        };
        match event {
            // Without a size, the desktop has not decided yet.
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                look.size = Some((width, height));
            }
            xdg_toplevel::Event::Close => look.is_closed = true,
            _ => {}
        }
    }
}

impl Dispatch<XdgWmBase, ()> for super::State {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<WlCallback, usize> for super::State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(look) = state.cover.surfaces.get_mut(*at) {
            look.busy_since = None;
        }
    }
}

/// The numbers say which picture of which window it is.
impl Dispatch<WlBuffer, (usize, usize)> for super::State {
    fn event(
        state: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        (at, n): &(usize, usize),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event
            && let Some(look) = state.cover.surfaces.get_mut(*at)
        {
            look.in_use[*n] = false;
        }
    }
}

impl Dispatch<WlSurface, usize> for super::State {
    fn event(
        _: &mut Self,
        _: &WlSurface,
        _: wl_surface::Event,
        _: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

silent! {
    super::State:
    WlCompositor, wl_compositor;
    WpViewport, wp_viewport;
    WpViewporter, wp_viewporter;
    XdgActivationV1, xdg_activation_v1;
    ZwlrLayerShellV1, zwlr_layer_shell_v1;
}
