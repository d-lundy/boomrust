//! Captures and covers the displays on Wayland.

mod capture;
mod cover;
mod frame;
pub mod selection;

use std::{
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

pub use capture::{ask_portal, shots};
pub use cover::Cover;
pub use frame::Frame;
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::{self, Transform, WlOutput},
        wl_registry::{self, WlRegistry},
        wl_shm::{self, WlShm},
        wl_shm_pool::{self, WlShmPool},
    },
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::{self, ZxdgOutputManagerV1},
    zxdg_output_v1::{self, ZxdgOutputV1},
};

use super::{capture::Display, shared::Shared};
use crate::core::selection::PointRect;

/// A display as the desktop describes it.
struct Output {
    proxy: WlOutput,
    display: Display,
    /// How its pixels are turned, for a screen that stands on its side.
    turn: Transform,
}

/// What the desktop has told so far.
#[derive(Default)]
struct State {
    outputs: Vec<Output>,
    copying: capture::Copying,
    cover: cover::State,
}

pub struct Wayland {
    /// Closes when dropped.
    _connection: Connection,
    globals: GlobalList,
    queue: EventQueue<State>,
    state: State,
}

/// The programmer's words for what went wrong mean nothing to the user.
fn failed(_: impl std::error::Error) -> String {
    "The desktop did not answer as expected.".into()
}

impl Wayland {
    pub fn connect() -> Result<Self, String> {
        let connection =
            Connection::connect_to_env().map_err(|_| "There is no Wayland desktop.".to_string())?;
        let (globals, queue) = registry_queue_init::<State>(&connection).map_err(failed)?;
        let mut wayland = Self {
            _connection: connection,
            globals,
            queue,
            state: State::default(),
        };
        wayland.find_outputs()?;
        Ok(wayland)
    }

    fn find_outputs(&mut self) -> Result<(), String> {
        let handle = self.queue.handle();
        let list = self.globals.contents().clone_list();
        let outputs = list.iter().filter(|g| g.interface == "wl_output");
        let registry = self.globals.registry();
        for (at, global) in outputs.enumerate() {
            let version = global.version.min(4);
            let proxy = registry.bind(global.name, version, &handle, at);
            self.state.outputs.push(Output {
                proxy,
                display: Display {
                    name: format!("display-{}", at + 1),
                    area: PointRect {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    },
                    scale: 1.0,
                },
                turn: Transform::Normal,
            });
        }
        let places: ZxdgOutputManagerV1 = self
            .globals
            .bind(&handle, 1..=3, ())
            .map_err(|_| "This desktop does not tell where its displays are.")?;
        let details: Vec<_> = (0..)
            .zip(&self.state.outputs)
            .map(|(at, output): (usize, _)| places.get_xdg_output(&output.proxy, &handle, at))
            .collect();
        self.wait()?;
        for detail in details {
            detail.destroy();
        }
        self.state
            .outputs
            .retain(|output| output.display.area.width > 0.0 && output.display.area.height > 0.0);
        match self.state.outputs.is_empty() {
            true => Err("There is no display.".into()),
            false => Ok(()),
        }
    }

    /// Waits until the desktop has done everything it was asked for.
    fn wait(&mut self) -> Result<(), String> {
        self.queue
            .roundtrip(&mut self.state)
            .map(|_| ())
            .map_err(failed)
    }

    /// Waits for something to happen, but not longer than until then.
    fn wait_until(&mut self, until: Option<Instant>) -> Result<(), String> {
        if self
            .queue
            .dispatch_pending(&mut self.state)
            .map_err(failed)?
            > 0
        {
            return Ok(());
        }
        self.queue.flush().map_err(failed)?;
        let Some(guard) = self.queue.prepare_read() else {
            return Ok(());
        };
        let left = until.map_or(-1, |until| {
            let left = until.saturating_duration_since(Instant::now());
            // One more, so that the time has really come afterwards.
            left.as_millis().min(60_000) as i32 + 1
        });
        let mut wait = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: this is one valid entry, and the connection is open.
        if unsafe { libc::poll(&mut wait, 1, left) } > 0 {
            guard.read().map_err(failed)?;
        } else {
            drop(guard);
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map(|_| ())
            .map_err(failed)
    }

    /// Waits until `is_done`. A desktop that never answers must not block the next capture.
    fn wait_for(&mut self, is_done: impl Fn(&State) -> bool) -> Result<(), String> {
        const LONGEST_WAIT: Duration = Duration::from_secs(5);
        let until = Instant::now() + LONGEST_WAIT;
        while !is_done(&self.state) {
            if Instant::now() > until {
                return Err("The desktop did not answer in time.".into());
            }
            self.wait_until(Some(until))?;
        }
        Ok(())
    }

    fn has(&self, interface: &str) -> bool {
        let list = self.globals.contents();
        list.with_list(|list| list.iter().any(|global| global.interface == interface))
    }

    /// Memory that the desktop can use as a picture. `row` is how many pixels each row takes, and
    /// `name` comes back when the desktop is done with it.
    fn picture(
        &self,
        (width, height): (u32, u32),
        row: u32,
        format: wl_shm::Format,
        name: (usize, usize),
    ) -> Result<Picture, String> {
        let handle = self.queue.handle();
        let memory = Shared::new(row as usize * height as usize)
            .map_err(|error| crate::core::files::reason(&error))?;
        let shm: WlShm = self.globals.bind(&handle, 1..=1, ()).map_err(failed)?;
        let too_large = "The display is too large.";
        let sides = [width, height, row * 4].map(i32::try_from);
        let [Ok(width), Ok(height), Ok(stride)] = sides else {
            return Err(too_large.into());
        };
        let bytes = stride.checked_mul(height).ok_or(too_large)?;
        let pool = shm.create_pool(memory.file(), bytes, &handle, ());
        let buffer = pool.create_buffer(0, width, height, stride, format, &handle, name);
        pool.destroy();
        Ok(Picture { memory, buffer })
    }

    /// The area that all displays cover together.
    pub fn desktop(&self) -> PointRect {
        let areas = self.state.outputs.iter().map(|output| output.display.area);
        desktop(areas)
    }
}

/// Whether captures go through the portal here, which asks the user.
pub fn needs_portal() -> bool {
    Wayland::connect().is_ok_and(|wayland| {
        let has_own = wayland.has("zwlr_screencopy_manager_v1");
        !has_own && capture::from_kwin(&wayland.state.outputs[..1], false).is_err()
    })
}

/// Whether a program can put something above all windows here.
pub fn has_layers() -> bool {
    Wayland::connect().is_ok_and(|wayland| wayland.has("zwlr_layer_shell_v1"))
}

/// How an X11 window has to be so that it fits into this desktop.
pub struct ForX11 {
    /// Where the desktop starts.
    pub origin: (f64, f64),
    /// How many pixels of X11 one unit of the desktop has.
    pub scale: f64,
    /// Whether windows stay on top only if the desktop does not arrange them.
    pub is_free: bool,
}

/// `width` is that of the whole desktop on X11.
pub fn for_x11(width: f64) -> Result<ForX11, String> {
    let wayland = Wayland::connect()?;
    let desktop = wayland.desktop();
    Ok(ForX11 {
        origin: (desktop.x, desktop.y),
        scale: width / desktop.width,
        is_free: wayland.has("zwlr_screencopy_manager_v1"),
    })
}

/// Runs `ended` on the main thread once the desktop is gone, and with it the whole session.
pub fn when_ended(ended: fn()) {
    std::thread::spawn(move || {
        let Ok(connection) = Connection::connect_to_env() else {
            return;
        };
        let mut queue = connection.new_event_queue::<State>();
        let mut state = State::default();
        while queue.blocking_dispatch(&mut state).is_ok() {}
        super::on_main_thread(ended);
    });
}

/// Around all of these areas.
fn desktop(areas: impl Iterator<Item = PointRect>) -> PointRect {
    let around = areas.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        PointRect {
            x,
            y,
            width: (a.x + a.width).max(b.x + b.width) - x,
            height: (a.y + a.height).max(b.y + b.height) - y,
        }
    });
    around.unwrap_or(PointRect {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    })
}

/// For a picture that is used once.
const ONCE: (usize, usize) = (usize::MAX, 0);

struct Picture {
    memory: Shared,
    buffer: WlBuffer,
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The number is the place in the list.
impl Dispatch<WlOutput, usize> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Geometry {
            transform: WEnum::Value(turn),
            ..
        } = event
            && let Some(output) = state.outputs.get_mut(*at)
        {
            output.turn = turn;
        }
    }
}

impl Dispatch<ZxdgOutputV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.get_mut(*at) else {
            return;
        };
        let display = &mut output.display;
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                (display.area.x, display.area.y) = (x.into(), y.into());
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                (display.area.width, display.area.height) = (width.into(), height.into());
            }
            zxdg_output_v1::Event::Name { name } => display.name = name,
            _ => {}
        }
    }
}

/// For objects that say nothing boomrust needs to know.
macro_rules! silent {
    ($state:ty: $($object:ty, $module:ident;)*) => {
        $(impl Dispatch<$object, ()> for $state {
            fn event(
                _: &mut Self,
                _: &$object,
                _: $module::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        })*
    };
}
use silent;

silent! {
    State:
    WlShm, wl_shm;
    WlShmPool, wl_shm_pool;
    ZxdgOutputManagerV1, zxdg_output_manager_v1;
}
