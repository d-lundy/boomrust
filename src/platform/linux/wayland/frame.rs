//! The frame around a recorded area on desktops with layers, which are Sway, KDE and others.

use std::time::Instant;

use wayland_client::protocol::{
    wl_compositor::WlCompositor, wl_region, wl_region::WlRegion, wl_shm::Format,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity},
};

use super::{ONCE, Picture, Wayland, cover::Look, failed, silent};
use crate::{
    core::{
        recording::{FRAME_COLOR, Side},
        selection::PointRect,
    },
    platform::linux::{recorder::Order, recording_frame::sides},
};

/// The desktop closes its windows together with the connection.
pub struct Frame {
    wayland: Wayland,
    /// Which display it is on, and where that was.
    at: usize,
    display: PointRect,
    _pictures: Vec<Picture>,
}

impl Frame {
    pub fn show(order: &Order) -> Result<Self, String> {
        let mut wayland = Wayland::connect()?;
        let mut outputs = wayland.state.outputs.iter();
        let at = outputs.position(|output| output.display.name == order.display);
        let at = at.ok_or("The display is gone.")?;
        let display = wayland.state.outputs[at].display.area;
        let handle = wayland.queue.handle();
        let globals = &wayland.globals;
        let layers: ZwlrLayerShellV1 = globals.bind(&handle, 1..=4, ()).map_err(failed)?;
        // From now on, the desktop tells when the display changes.
        let places: ZxdgOutputManagerV1 = globals.bind(&handle, 1..=3, ()).map_err(failed)?;
        places.get_xdg_output(&wayland.state.outputs[at].proxy, &handle, at);

        let sides = sides(order, display, 1.0);
        let mut surfaces = Vec::new();
        for (n, side) in sides.iter().enumerate() {
            surfaces.push(wayland.layer(&layers, at, n, side)?);
        }
        let looks = surfaces.iter().map(|surface| Look::of(surface.clone()));
        wayland.state.cover.surfaces.extend(looks);
        wayland.wait_for(|state| {
            let mut looks = state.cover.surfaces.iter();
            looks.all(|look| look.size.is_some() || look.is_closed)
        })?;
        let mut pictures = Vec::new();
        for (surface, side) in surfaces.iter().zip(&sides) {
            let picture = wayland.side(side)?;
            surface.attach(Some(&picture.buffer), 0, 0);
            surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            surface.commit();
            pictures.push(picture);
        }
        wayland.queue.flush().map_err(failed)?;
        Ok(Self {
            wayland,
            at,
            display,
            _pictures: pictures,
        })
    }

    pub fn is_right(&mut self) -> bool {
        if self.wayland.wait_until(Some(Instant::now())).is_err() {
            return false;
        }
        let state = &self.wayland.state;
        let is_closed = state.cover.surfaces.iter().any(|look| look.is_closed);
        !is_closed && state.outputs[self.at].display.area == self.display
    }
}

impl Wayland {
    /// A window over everything, also over panels, that never gets the mouse or the keyboard.
    fn layer(
        &self,
        layers: &ZwlrLayerShellV1,
        output: usize,
        n: usize,
        side: &Side,
    ) -> Result<WlSurface, String> {
        let handle = self.queue.handle();
        let compositor: WlCompositor = self.globals.bind(&handle, 4..=5, ()).map_err(failed)?;
        let surface = compositor.create_surface(&handle, n);
        let nothing = compositor.create_region(&handle, ());
        surface.set_input_region(Some(&nothing));
        nothing.destroy();
        let output = &self.state.outputs[output].proxy;
        let name = "boomrust".into();
        let layer =
            layers.get_layer_surface(&surface, Some(output), Layer::Overlay, name, &handle, n);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_margin(side.area.top, 0, 0, side.area.left);
        layer.set_size(side.area.width(), side.area.height());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        surface.commit();
        Ok(surface)
    }

    fn side(&self, side: &Side) -> Result<Picture, String> {
        let (width, height) = side.area.size();
        // KDE leaves a black line beside pictures without opacity, at scales such as 150%.
        let mut picture = self.picture((width, height), width, Format::Argb8888, ONCE)?;
        let colored = side.colored;
        let [r, g, b] = FRAME_COLOR;
        let color = u32::from_be_bytes([255, r, g, b]);
        for (n, pixel) in (0..).zip(picture.memory.pixels()) {
            let x = side.area.left + n % width as i32;
            let y = side.area.top + n / width as i32;
            let is_colored = (colored.left..colored.right).contains(&x)
                && (colored.top..colored.bottom).contains(&y);
            *pixel = if is_colored { color } else { 0xffff_ffff };
        }
        Ok(picture)
    }
}

silent! {
    super::State:
    WlRegion, wl_region;
}
