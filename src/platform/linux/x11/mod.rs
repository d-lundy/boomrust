//! Captures and covers the screen on X11.

pub mod frame;
pub mod front;
pub mod pin;
pub mod selection;

use std::{
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event as XEvent,
        randr::ConnectionExt as _,
        shm::{self, ConnectionExt as _},
        xfixes::ConnectionExt as _,
        xproto::{
            Atom, AtomEnum, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
            CreateWindowAux, EventMask, GetGeometryReply, GrabMode, GrabStatus, ImageFormat,
            InputFocus, KeyButMask, MapState, Screen, VisualClass, Visualtype, Window, WindowClass,
        },
    },
    resource_manager,
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{
    canvas::{Canvas, Frame, convert},
    capture::{Display, Shot},
    capture_screen::{CaptureScreen, Event, Held},
    keyboard,
    select::Stage,
    shared::Shared,
};
use crate::core::{geometry::Area, selection::PointRect};

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _GTK_FRAME_EXTENTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STATE_STICKY,
        _NET_WM_USER_TIME,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_UTILITY,
        _NET_WORKAREA,
        _MOTIF_WM_HINTS,
        UTF8_STRING,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
    }
}

/// The frame around a window, which belongs to it, and a shadow that it draws itself, which does not.
/// Both as left, right, top and bottom.
pub type Edges = ([f64; 4], [f64; 4]);

pub struct X11 {
    pub connection: RustConnection,
    pub screen: Screen,
    pub atoms: Atoms,
    has_shared_memory: bool,
}

/// Whether something mixes the windows of the screen, so that they can be clear.
pub fn can_be_clear() -> bool {
    let Ok((connection, number)) = x11rb::connect(None) else {
        return false;
    };
    let owner = || {
        let name = format!("_NET_WM_CM_S{number}");
        let atom = connection.intern_atom(false, name.as_bytes()).ok()?;
        let atom = atom.reply().ok()?.atom;
        let owner = connection.get_selection_owner(atom).ok()?;
        Some(owner.reply().ok()?.owner)
    };
    owner().is_some_and(|owner| owner != NONE)
}

/// The part that both have.
fn common(one: PointRect, other: PointRect) -> Option<PointRect> {
    let (x, y) = (one.x.max(other.x), one.y.max(other.y));
    let width = (one.x + one.width).min(other.x + other.width) - x;
    let height = (one.y + one.height).min(other.y + other.height) - y;
    (width > 0.0 && height > 0.0).then_some(PointRect {
        x,
        y,
        width,
        height,
    })
}

/// The programmer's words for what went wrong mean nothing to the user.
pub fn failed(_: impl std::error::Error) -> String {
    "The X11 display server did not answer as expected.".into()
}

impl X11 {
    pub fn connect() -> Result<Self, String> {
        let (connection, number) =
            x11rb::connect(None).map_err(|_| "There is no X11 display server.".to_string())?;
        let atoms = Atoms::new(&connection)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let version = connection
            .extension_information(shm::X11_EXTENSION_NAME)
            .ok()
            .flatten()
            .and_then(|_| connection.shm_query_version().ok()?.reply().ok());
        let screen = connection.setup().roots[number].clone();
        Ok(Self {
            // Files can be passed on since 1.2, but not to another computer.
            has_shared_memory: version
                .is_some_and(|v| (v.major_version, v.minor_version) >= (1, 2)),
            connection,
            screen,
            atoms,
        })
    }

    /// Waits for the next event, but not longer than until then.
    pub fn next_event(&self, until: Instant) -> Result<Option<XEvent>, String> {
        self.connection.flush().map_err(failed)?;
        loop {
            if let Some(event) = self.connection.poll_for_event().map_err(failed)? {
                return Ok(Some(event));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            let mut wait = libc::pollfd {
                fd: self.connection.stream().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let left = left.as_millis().clamp(1, 60_000) as i32;
            // SAFETY: this is one valid entry, and the connection is open.
            unsafe { libc::poll(&mut wait, 1, left) };
        }
    }

    pub fn desktop(&self) -> PointRect {
        PointRect {
            x: 0.0,
            y: 0.0,
            width: self.screen.width_in_pixels.into(),
            height: self.screen.height_in_pixels.into(),
        }
    }

    /// All displays. X11 has one scale for all of them, in the settings for letters.
    pub fn displays(&self) -> Vec<Display> {
        let resources = resource_manager::new_from_default(&self.connection).ok();
        let dots = resources.and_then(|r| r.get_value::<f64>("Xft.dpi", "").ok().flatten());
        let scale = dots.map_or(1.0, |dots| (dots / 96.0 * 4.0).round() / 4.0);
        let scale = scale.clamp(1.0, 4.0);
        let monitors = self
            .connection
            .randr_get_monitors(self.screen.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let mut displays: Vec<_> = monitors
            .into_iter()
            .flat_map(|reply| reply.monitors)
            .filter(|monitor| monitor.width > 0 && monitor.height > 0)
            .map(|monitor| Display {
                name: self.atom_name(monitor.name),
                area: PointRect {
                    x: monitor.x.into(),
                    y: monitor.y.into(),
                    width: monitor.width.into(),
                    height: monitor.height.into(),
                },
                scale,
            })
            .collect();
        if displays.is_empty() {
            displays.push(Display {
                name: "screen".into(),
                area: self.desktop(),
                scale,
            });
        }
        displays
    }

    fn atom_name(&self, atom: Atom) -> String {
        let reply = self
            .connection
            .get_atom_name(atom)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        reply
            .and_then(|reply| String::from_utf8(reply.name).ok())
            .unwrap_or_else(|| "screen".into())
    }

    pub fn pointer(&self) -> (f64, f64) {
        let reply = self
            .connection
            .query_pointer(self.screen.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        reply.map_or((0.0, 0.0), |at| (at.root_x.into(), at.root_y.into()))
    }

    /// The display with the pointer.
    pub fn display(&self) -> Display {
        let at = self.pointer();
        let displays = self.displays();
        let areas: Vec<_> = displays.iter().map(|display| display.area).collect();
        let under = crate::core::selection::topmost(&areas, at);
        let found = displays.iter().find(|d| Some(d.area) == under);
        found.unwrap_or(&displays[0]).clone()
    }

    /// Freezes the display with the pointer.
    pub fn capture(&self, with_pointer: bool) -> Result<Shot, String> {
        let display = self.display();
        let mut picture = self.picture(display.area)?;
        if with_pointer {
            // Without it, the picture is still worth something.
            let _ = self.draw_pointer(&mut picture, display.area);
        }
        let windows = self
            .windows()
            .into_iter()
            .map(|window| PointRect {
                x: window.x - display.area.x,
                y: window.y - display.area.y,
                ..window
            })
            .collect();
        Ok(Shot {
            display,
            picture,
            windows,
        })
    }

    fn visual(&self, id: u32) -> Option<Visualtype> {
        let mut depths = self.screen.allowed_depths.iter();
        depths.find_map(|depth| {
            let mut visuals = depth.visuals.iter();
            visuals.find(|visual| visual.visual_id == id).copied()
        })
    }

    fn picture(&self, area: PointRect) -> Result<Canvas, String> {
        let mut canvas = Canvas::new(area.width as u32, area.height as u32)?;
        let (x, y) = (area.x as i16, area.y as i16);
        let (width, height) = (area.width as u16, area.height as u16);
        let visual = self
            .visual(self.screen.root_visual)
            .ok_or("The screen has no colors that boomrust knows.")?;
        let bits = [visual.red_mask, visual.green_mask, visual.blue_mask];
        if self.pixel_bits(self.screen.root_depth) != Some(32) {
            return Err("boomrust needs a screen with 24 or 30 bits of color.".into());
        }
        let connection = &self.connection;
        if self.has_shared_memory {
            let mut memory = Shared::new(canvas.pixels.len())
                .map_err(|error| crate::core::files::reason(&error))?;
            let segment = self.attach(&memory)?;
            let taken = connection
                .shm_get_image(
                    self.screen.root,
                    x,
                    y,
                    width,
                    height,
                    u32::MAX,
                    ImageFormat::Z_PIXMAP.into(),
                    segment,
                    0,
                )
                .map_err(failed)?
                .reply();
            let _ = connection.shm_detach(segment);
            if taken.is_ok() {
                convert(memory.pixels(), &mut canvas.pixels, bits);
                return Ok(canvas);
            }
        }
        // Slower, but works for a display server on another computer. An answer has a limit, so
        // ask for a few rows at a time.
        let rows = (4 * 1024 * 1024 / (usize::from(width) * 4)).max(1);
        for (at, part) in canvas
            .pixels
            .chunks_mut(rows * usize::from(width))
            .enumerate()
        {
            let count = part.len() / usize::from(width);
            let image = connection
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    self.screen.root,
                    x,
                    y + (at * rows) as i16,
                    width,
                    count as u16,
                    u32::MAX,
                )
                .map_err(failed)?
                .reply()
                .map_err(failed)?;
            let pixels: Vec<u32> = image
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| u32::from_le_bytes(*bytes))
                .collect();
            if pixels.len() < part.len() {
                return Err("The X11 display server sent only a part of the picture.".into());
            }
            convert(&pixels, part, bits);
        }
        Ok(canvas)
    }

    fn pixel_bits(&self, depth: u8) -> Option<u8> {
        let formats = &self.connection.setup().pixmap_formats;
        let format = formats.iter().find(|format| format.depth == depth);
        format.map(|format| format.bits_per_pixel)
    }

    fn attach(&self, memory: &Shared) -> Result<shm::Seg, String> {
        let segment = self.connection.generate_id().map_err(failed)?;
        let file = memory
            .file()
            .try_clone_to_owned()
            .map_err(|error| crate::core::files::reason(&error))?;
        self.connection
            .shm_attach_fd(segment, file, false)
            .map_err(failed)?
            .check()
            .map_err(failed)?;
        Ok(segment)
    }

    fn draw_pointer(&self, picture: &mut Canvas, area: PointRect) -> Result<(), String> {
        let connection = &self.connection;
        connection
            .xfixes_query_version(5, 0)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let pointer = connection
            .xfixes_get_cursor_image()
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let left = i32::from(pointer.x) - i32::from(pointer.xhot) - area.x as i32;
        let top = i32::from(pointer.y) - i32::from(pointer.yhot) - area.y as i32;
        let (width, height) = (i32::from(pointer.width), i32::from(pointer.height));
        for (n, over) in (0..width * height).zip(&pointer.cursor_image) {
            let (x, y) = (left + n % width, top + n / width);
            if (0..picture.width).contains(&x) && (0..picture.height).contains(&y) {
                let under = &mut picture.pixels[(y * picture.width + x) as usize];
                // The opacity is multiplied in.
                let clear = 255 - (over >> 24);
                let channel = |shift: u32| {
                    let sum = (over >> shift & 255) + ((*under >> shift & 255) * clear + 127) / 255;
                    sum.min(255) << shift
                };
                *under = 0xff00_0000 | channel(16) | channel(8) | channel(0);
            }
        }
        Ok(())
    }

    pub fn numbers(&self, window: Window, name: Atom, kind: AtomEnum) -> Vec<u32> {
        let reply = self
            .connection
            .get_property(false, window, name, kind, 0, 4096)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        reply
            .and_then(|reply| Some(reply.value32()?.collect()))
            .unwrap_or_default()
    }

    /// All displays without the panels of the desktop, which tells only one area for all of them.
    pub fn free_areas(&self) -> Vec<PointRect> {
        let root = self.screen.root;
        let current = self.numbers(root, self.atoms._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL);
        let at = current.first().map_or(0, |at| *at as usize * 4);
        let all = self.numbers(root, self.atoms._NET_WORKAREA, AtomEnum::CARDINAL);
        let free = match all.get(at..at + 4) {
            Some(&[x, y, width, height]) if width > 0 && height > 0 => PointRect {
                x: x.into(),
                y: y.into(),
                width: width.into(),
                height: height.into(),
            },
            _ => self.desktop(),
        };
        let displays = self.displays().into_iter();
        displays
            // Something is wrong with an area that leaves nothing of a display.
            .map(|display| common(display.area, free).unwrap_or(display.area))
            .collect()
    }

    /// Puts the newest window of this process exactly there, and gives it the keyboard if wanted. No window
    /// manager does it for a window like this. Returns false while the window can't be seen yet.
    pub fn cover_with_newest(&self, area: PointRect, has_keyboard: bool) -> bool {
        let Some(window) = self.newest() else {
            return false;
        };
        let place = ConfigureWindowAux::new()
            .x(area.x as i32)
            .y(area.y as i32)
            .width(area.width as u32)
            .height(area.height as u32);
        let _ = self.connection.configure_window(window, &place);
        if has_keyboard {
            self.give_keyboard(window);
        }
        // Waits for the answer, because the connection ends with this.
        let _ = self.connection.sync();
        true
    }

    /// Moves it to where `place` says, which gets its size. Returns whether it was there already.
    pub fn move_newest(
        &self,
        place: impl Fn((i32, i32)) -> (i32, i32),
        has_keyboard: bool,
    ) -> bool {
        let Some(window) = self.newest() else {
            return false;
        };
        let size = self.connection.get_geometry(window).ok();
        let Some(size) = size.and_then(|cookie| cookie.reply().ok()) else {
            return false;
        };
        let (x, y) = place((size.width.into(), size.height.into()));
        let place = ConfigureWindowAux::new().x(x).y(y);
        let _ = self.connection.configure_window(window, &place);
        if has_keyboard {
            self.give_keyboard(window);
        }
        let _ = self.connection.sync();
        true
    }

    fn give_keyboard(&self, window: Window) {
        let time = x11rb::CURRENT_TIME;
        let _ = self
            .connection
            .set_input_focus(InputFocus::PARENT, window, time);
    }

    /// The window of this process that is on top, once it can be seen.
    fn newest(&self) -> Option<Window> {
        let own = std::process::id();
        let tree = self.connection.query_tree(self.screen.root).ok()?;
        let tree = tree.reply().ok()?;
        let is_own = |window: &&Window| {
            let kind = AtomEnum::CARDINAL;
            self.numbers(**window, self.atoms._NET_WM_PID, kind) == [own]
        };
        // From the bottom to the top.
        let window = *tree.children.iter().rev().find(is_own)?;
        let look = self.connection.get_window_attributes(window).ok()?;
        let look = look.reply().ok()?;
        (look.map_state == MapState::VIEWABLE).then_some(window)
    }

    /// Where the visible windows are, from front to back.
    fn windows(&self) -> Vec<PointRect> {
        let root = self.screen.root;
        let list = self.numbers(root, self.atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW);
        if list.is_empty() {
            // There is no window manager that says more.
            let tree = self.connection.query_tree(root).ok();
            let tree = tree.and_then(|cookie| cookie.reply().ok());
            let children = tree.map(|tree| tree.children).unwrap_or_default();
            let areas = children.into_iter().rev();
            return areas.filter_map(|window| self.place(window)).collect();
        }
        let desktop = self.numbers(root, self.atoms._NET_CURRENT_DESKTOP, AtomEnum::CARDINAL);
        let is_here = |window: &Window| {
            let on = self.numbers(*window, self.atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL);
            let state = self.numbers(*window, self.atoms._NET_WM_STATE, AtomEnum::ATOM);
            let is_on_all = on.first() == Some(&u32::MAX);
            (on.is_empty() || desktop.is_empty() || is_on_all || on[0] == desktop[0])
                && !state.contains(&self.atoms._NET_WM_STATE_HIDDEN)
        };
        let list = list.into_iter().rev().filter(is_here);
        list.filter_map(|window| self.frame(window)).collect()
    }

    pub fn edges(&self, window: Window) -> Edges {
        let sides = |name| {
            let sides = self.numbers(window, name, AtomEnum::CARDINAL);
            <[u32; 4]>::try_from(sides).map_or([0.0; 4], |sides| sides.map(f64::from))
        };
        (
            sides(self.atoms._NET_FRAME_EXTENTS),
            sides(self.atoms._GTK_FRAME_EXTENTS),
        )
    }

    /// Where a window is for the user.
    pub fn frame(&self, window: Window) -> Option<PointRect> {
        let place = self.place(window)?;
        let (frame, shadow) = self.edges(window);
        let [left, right, top, bottom] = [0, 1, 2, 3].map(|side| frame[side] - shadow[side]);
        Some(PointRect {
            x: place.x - left,
            y: place.y - top,
            width: place.width + left + right,
            height: place.height + top + bottom,
        })
    }

    /// Where a window is on the desktop, if it can be seen.
    fn place(&self, window: Window) -> Option<PointRect> {
        let connection = &self.connection;
        let state = connection.get_window_attributes(window).ok()?;
        let size = connection.get_geometry(window).ok()?;
        let origin = connection
            .translate_coordinates(window, self.screen.root, 0, 0)
            .ok()?;
        let state = state.reply().ok()?;
        let is_seen =
            state.map_state == MapState::VIEWABLE && state.class != WindowClass::INPUT_ONLY;
        let GetGeometryReply { width, height, .. } = size.reply().ok()?;
        let origin = origin.reply().ok()?;
        (is_seen && width > 1 && height > 1).then(|| PointRect {
            x: origin.dst_x.into(),
            y: origin.dst_y.into(),
            width: width.into(),
            height: height.into(),
        })
    }

    /// Colors with 8 bits each, in the order that `Canvas` has.
    fn usual_visual(&self) -> Result<Visualtype, String> {
        let is_usual = |visual: &Visualtype| {
            visual.class == VisualClass::TRUE_COLOR
                && (visual.red_mask, visual.green_mask, visual.blue_mask)
                    == (0x00ff_0000, 0xff00, 0xff)
        };
        let mine = self.visual(self.screen.root_visual).filter(is_usual);
        let depths = self.screen.allowed_depths.iter();
        let mut others = depths
            .filter(|depth| depth.depth == 24)
            .flat_map(|depth| &depth.visuals);
        mine.filter(|_| self.screen.root_depth == 24)
            .or_else(|| others.find(|visual| is_usual(visual)).copied())
            .ok_or_else(|| "The screen has no colors that boomrust knows.".into())
    }
}

/// A window that shows pixels from memory.
pub struct Board {
    pub window: Window,
    graphics: u32,
    size: (u16, u16),
    memory: Memory,
}

enum Memory {
    Shared(Shared, shm::Seg),
    Own(Vec<u32>),
}

impl Board {
    /// The window does not show yet.
    pub fn new(
        x11: &X11,
        area: PointRect,
        is_free: bool,
        events: EventMask,
    ) -> Result<Self, String> {
        let connection = &x11.connection;
        let window = connection.generate_id().map_err(failed)?;
        let graphics = connection.generate_id().map_err(failed)?;
        let colors = connection.generate_id().map_err(failed)?;
        let visual = x11.usual_visual()?;
        let size = (area.width as u16, area.height as u16);
        let root = x11.screen.root;
        connection
            .create_colormap(ColormapAlloc::NONE, colors, root, visual.visual_id)
            .map_err(failed)?;
        // Without a background, X11 does not paint the window before boomrust does.
        let look = CreateWindowAux::new()
            .override_redirect(u32::from(is_free))
            .border_pixel(0)
            .colormap(colors)
            .event_mask(events);
        let is_same = visual.visual_id == x11.screen.root_visual;
        connection
            .create_window(
                if is_same { COPY_DEPTH_FROM_PARENT } else { 24 },
                window,
                root,
                area.x as i16,
                area.y as i16,
                size.0,
                size.1,
                0,
                WindowClass::INPUT_OUTPUT,
                visual.visual_id,
                &look,
            )
            .map_err(failed)?
            .check()
            .map_err(failed)?;
        connection
            .create_gc(graphics, window, &CreateGCAux::new().graphics_exposures(0))
            .map_err(failed)?;
        Ok(Self {
            window,
            graphics,
            memory: Self::memory(x11, size)?,
            size,
        })
    }

    fn memory(x11: &X11, size: (u16, u16)) -> Result<Memory, String> {
        let count = usize::from(size.0) * usize::from(size.1);
        if x11.has_shared_memory
            && let Ok(memory) = Shared::new(count)
            && let Ok(segment) = x11.attach(&memory)
        {
            return Ok(Memory::Shared(memory, segment));
        }
        Ok(Memory::Own(vec![0; count]))
    }

    /// Follows a window that got another size.
    pub fn resize(&mut self, x11: &X11, size: (u16, u16)) -> Result<(), String> {
        if self.size != size {
            self.forget(x11);
            self.memory = Self::memory(x11, size)?;
            self.size = size;
        }
        Ok(())
    }

    fn forget(&self, x11: &X11) {
        if let Memory::Shared(_, segment) = self.memory {
            let _ = x11.connection.shm_detach(segment);
        }
    }

    pub fn frame(&mut self) -> Frame<'_> {
        Frame {
            width: self.size.0.into(),
            height: self.size.1.into(),
            pixels: match &mut self.memory {
                Memory::Shared(memory, _) => memory.pixels(),
                Memory::Own(pixels) => pixels,
            },
        }
    }

    /// Shows what was drawn in these areas, and waits until X11 has read it.
    pub fn show(&self, x11: &X11, areas: &[Area]) -> Result<(), String> {
        let connection = &x11.connection;
        for area in areas {
            let (width, height) = (area.width() as u16, area.height() as u16);
            match &self.memory {
                Memory::Shared(_, segment) => {
                    connection
                        .shm_put_image(
                            self.window,
                            self.graphics,
                            self.size.0,
                            self.size.1,
                            area.left as u16,
                            area.top as u16,
                            width,
                            height,
                            area.left as i16,
                            area.top as i16,
                            24,
                            ImageFormat::Z_PIXMAP.into(),
                            false,
                            *segment,
                            0,
                        )
                        .map_err(failed)?;
                }
                Memory::Own(pixels) => {
                    let most = connection.maximum_request_bytes() - 64;
                    let rows = (most / (usize::from(width) * 4)).max(1);
                    for top in (area.top..area.bottom).step_by(rows) {
                        let bottom = area.bottom.min(top + rows as i32);
                        let bytes = (top..bottom).flat_map(|y| {
                            let start = y as usize * usize::from(self.size.0);
                            let row = start + area.left as usize..start + area.right as usize;
                            pixels[row].iter().flat_map(|pixel| pixel.to_le_bytes())
                        });
                        connection
                            .put_image(
                                ImageFormat::Z_PIXMAP,
                                self.window,
                                self.graphics,
                                width,
                                (bottom - top) as u16,
                                area.left as i16,
                                top as i16,
                                0,
                                24,
                                &bytes.collect::<Vec<_>>(),
                            )
                            .map_err(failed)?;
                    }
                }
            }
        }
        x11.finish()
    }

    pub fn close(self, x11: &X11) {
        self.forget(x11);
        let _ = x11.connection.destroy_window(self.window);
        let _ = x11.finish();
    }
}

impl X11 {
    /// Waits until everything that was asked for is done.
    pub fn finish(&self) -> Result<(), String> {
        let answer = self.connection.get_input_focus().map_err(failed)?;
        answer.reply().map_err(failed)?;
        Ok(())
    }
}

/// The symbols on the keys, as X11 has them.
pub struct KeyMap {
    first: u8,
    per_key: usize,
    symbols: Vec<u32>,
}

impl KeyMap {
    pub fn new(x11: &X11) -> Result<Self, String> {
        let setup = x11.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = x11
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok(Self {
            first,
            per_key: usize::from(map.keysyms_per_keycode).max(1),
            symbols: map.keysyms,
        })
    }

    fn of(&self, code: u8) -> &[u32] {
        let start = usize::from(code.saturating_sub(self.first)) * self.per_key;
        self.symbols.get(start..start + self.per_key).unwrap_or(&[])
    }

    /// What is printed on a key, in the layout that is used now.
    pub fn symbol(&self, code: u8, state: u16) -> u32 {
        let symbols = self.of(code);
        let at = |n: usize| symbols.get(n).copied().filter(|symbol| *symbol != 0);
        // Each layout has two symbols: without and with Shift.
        let layout = usize::from(state >> 13 & 3);
        at(layout.min(1) * 2).or_else(|| at(0)).unwrap_or(0)
    }

    /// The keys that have this symbol without Shift.
    pub fn codes(&self, symbol: u32) -> Vec<u8> {
        let codes = (self.first..=u8::MAX).filter(|code| {
            let symbols = self.of(*code);
            [0, 2].iter().any(|n| symbols.get(*n) == Some(&symbol))
        });
        codes.collect()
    }
}

/// The window over the display with the pointer.
pub struct Cover {
    x11: X11,
    keys: KeyMap,
    board: Option<Board>,
}

impl Cover {
    pub fn new(x11: X11) -> Result<Self, String> {
        Ok(Self {
            keys: KeyMap::new(&x11)?,
            x11,
            board: None,
        })
    }

    /// Takes the mouse and the keyboard. A menu that is open, or a shortcut that is still being
    /// pressed, can hold them for a moment.
    fn grab(&self, window: Window) -> Result<(), String> {
        const LONGEST_WAIT: Duration = Duration::from_millis(1500);
        let connection = &self.x11.connection;
        let font = connection.generate_id().map_err(failed)?;
        let cross = connection.generate_id().map_err(failed)?;
        connection.open_font(font, b"cursor").map_err(failed)?;
        // Number 34 in this font is a cross, and the next one is its outline.
        connection
            .create_glyph_cursor(
                cross,
                font,
                font,
                34,
                35,
                0,
                0,
                0,
                u16::MAX,
                u16::MAX,
                u16::MAX,
            )
            .map_err(failed)?;
        let start = Instant::now();
        let mut has = [false; 2];
        loop {
            if !has[0] {
                let reply = connection
                    .grab_keyboard(
                        true,
                        window,
                        x11rb::CURRENT_TIME,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .map_err(failed)?
                    .reply()
                    .map_err(failed)?;
                has[0] = reply.status == GrabStatus::SUCCESS;
            }
            if !has[1] {
                let wanted =
                    EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
                let reply = connection
                    .grab_pointer(
                        true,
                        window,
                        wanted,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                        NONE,
                        cross,
                        x11rb::CURRENT_TIME,
                    )
                    .map_err(failed)?
                    .reply()
                    .map_err(failed)?;
                has[1] = reply.status == GrabStatus::SUCCESS;
            }
            if has == [true; 2] {
                return Ok(());
            }
            if start.elapsed() > LONGEST_WAIT {
                return Err("Another program keeps the mouse or the keyboard.".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn paint(&mut self, screen: &mut CaptureScreen, areas: &[Area]) -> Result<(), String> {
        if let Some(board) = &mut self.board {
            for area in areas {
                screen.draw(&mut board.frame(), *area);
            }
            board.show(&self.x11, areas)?;
        }
        Ok(())
    }

    fn translate(&self, event: XEvent, screen: &mut CaptureScreen) -> Result<(), String> {
        let at = |x: i16, y: i16| Event::PointerMoved(x.into(), y.into());
        match event {
            XEvent::MotionNotify(event) => screen.handle(at(event.event_x, event.event_y)),
            XEvent::ButtonPress(event) => {
                screen.handle(at(event.event_x, event.event_y));
                match event.detail {
                    1 => screen.handle(Event::LeftDown),
                    3 => screen.handle(Event::RightDown),
                    4 => screen.handle(Event::Scrolled(1.0)),
                    5 => screen.handle(Event::Scrolled(-1.0)),
                    _ => {}
                }
            }
            XEvent::ButtonRelease(event) if event.detail == 1 => {
                screen.handle(at(event.event_x, event.event_y));
                screen.handle(Event::LeftUp);
            }
            XEvent::KeyPress(event) | XEvent::KeyRelease(event) => {
                let state = u16::from(event.state);
                let symbol = self.keys.symbol(event.detail, state);
                let place = u32::from(event.detail).saturating_sub(8);
                if let Some(key) = keyboard::on_capture_screen(symbol, place) {
                    let has = |mask: KeyButMask| state & u16::from(mask) != 0;
                    let held = Held {
                        control: has(KeyButMask::CONTROL),
                        option: has(KeyButMask::MOD1),
                        shift: has(KeyButMask::SHIFT),
                    };
                    let is_down =
                        event.response_type & 0x7f == x11rb::protocol::xproto::KEY_PRESS_EVENT;
                    screen.handle(match is_down {
                        true => Event::KeyDown(key, held),
                        false => Event::KeyUp(key),
                    });
                }
            }
            XEvent::Error(_) => {}
            _ => {}
        }
        Ok(())
    }
}

impl Stage for Cover {
    fn open(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String> {
        let screen = &mut screens[0];
        let area = screen.shot().display.area;
        let events = EventMask::EXPOSURE
            | EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION;
        let board = Board::new(&self.x11, area, true, events)?;
        let window = board.window;
        self.board = Some(board);
        let (x, y) = self.x11.pointer();
        screen.handle(Event::PointerMoved(x - area.x, y - area.y));
        screen.changes();
        let all = screen.shot().picture.area();
        if let Some(board) = &mut self.board {
            screen.draw(&mut board.frame(), all);
        }
        self.x11.connection.map_window(window).map_err(failed)?;
        if let Some(board) = &self.board {
            board.show(&self.x11, &[all])?;
        }
        self.grab(window)
    }

    fn next(&mut self, screens: &mut [CaptureScreen]) -> Result<(), String> {
        let screen = &mut screens[0];
        let mut events = vec![self.x11.connection.wait_for_event().map_err(failed)?];
        while let Some(event) = self.x11.connection.poll_for_event().map_err(failed)? {
            // Only the last of several movements counts.
            if let (Some(XEvent::MotionNotify(_)), XEvent::MotionNotify(_)) =
                (events.last(), &event)
            {
                events.pop();
            }
            events.push(event);
        }
        for event in events {
            if let XEvent::Expose(part) = event {
                let (left, top) = (i32::from(part.x), i32::from(part.y));
                let (right, bottom) = (left + i32::from(part.width), top + i32::from(part.height));
                self.paint(screen, &[Area::new(left, top, right, bottom)])?;
            } else {
                self.translate(event, screen)?;
            }
        }
        let changes = screen.changes();
        self.paint(screen, &changes)
    }

    fn close(&mut self) {
        let _ = self.x11.connection.ungrab_pointer(x11rb::CURRENT_TIME);
        let _ = self.x11.connection.ungrab_keyboard(x11rb::CURRENT_TIME);
        if let Some(board) = self.board.take() {
            board.close(&self.x11);
        }
    }
}
