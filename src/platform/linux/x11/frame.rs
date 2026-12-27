//! The frame around a recorded area on X11.

use std::time::Instant;

use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        randr::{ConnectionExt as _, NotifyMask},
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            ClipOrdering, ColormapAlloc, ConnectionExt as _, CreateWindowAux, Window, WindowClass,
        },
    },
};

use super::{X11, failed};
use crate::{
    core::{
        geometry::Area,
        recording::{FRAME_COLOR, Side},
        selection::PointRect,
    },
    platform::linux::{recorder::Order, recording_frame::sides},
};

/// X11 closes its windows together with the connection.
pub struct Frame {
    x11: X11,
    name: String,
    display: PointRect,
}

impl Frame {
    pub fn show(order: &Order) -> Result<Self, String> {
        let x11 = X11::connect()?;
        let area = place_of(&x11, &order.display).ok_or("The display is gone.")?;
        let changes = NotifyMask::SCREEN_CHANGE;
        x11.connection
            .randr_select_input(x11.screen.root, changes)
            .map_err(failed)?;
        let origin = (area.x as i32, area.y as i32);
        for side in sides(order, area, x11.display().scale) {
            let side = Side {
                area: moved(side.area, origin),
                colored: moved(side.colored, origin),
            };
            window(&x11, &side)?;
        }
        x11.connection.flush().map_err(failed)?;
        Ok(Self {
            x11,
            name: order.display.clone(),
            display: area,
        })
    }

    pub fn is_right(&mut self) -> bool {
        loop {
            match self.x11.next_event(Instant::now()) {
                Ok(None) => return true,
                Ok(Some(Event::RandrScreenChangeNotify(_))) => {
                    if place_of(&self.x11, &self.name) != Some(self.display) {
                        return false;
                    }
                }
                Ok(Some(_)) => {}
                Err(_) => return false,
            }
        }
    }
}

fn moved(area: Area, (x, y): (i32, i32)) -> Area {
    Area::new(area.left + x, area.top + y, area.right + x, area.bottom + y)
}

fn place_of(x11: &X11, name: &str) -> Option<PointRect> {
    let mut displays = x11.displays().into_iter();
    Some(displays.find(|display| display.name == name)?.area)
}

/// X11 itself fills it with its color, whenever that is needed.
fn window(x11: &X11, side: &Side) -> Result<(), String> {
    let connection = &x11.connection;
    let visual = x11.usual_visual()?;
    let colors = connection.generate_id().map_err(failed)?;
    let root = x11.screen.root;
    connection
        .create_colormap(ColormapAlloc::NONE, colors, root, visual.visual_id)
        .map_err(failed)?;
    let fill = |parent: Window, area: Area, [r, g, b]: [u8; 3]| -> Result<Window, String> {
        let window = connection.generate_id().map_err(failed)?;
        // No window manager arranges it, so it is in no list of windows and never gets the keyboard.
        let look = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(u32::from_be_bytes([0, r, g, b]))
            .border_pixel(0)
            .colormap(colors);
        connection
            .create_window(
                24,
                window,
                parent,
                area.left as i16,
                area.top as i16,
                area.width() as u16,
                area.height() as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                visual.visual_id,
                &look,
            )
            .map_err(failed)?
            .check()
            .map_err(failed)?;
        // Clicks reach what is under it.
        connection
            .shape_rectangles(
                SO::SET,
                SK::INPUT,
                ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[],
            )
            .map_err(failed)?;
        Ok(window)
    };
    let white = fill(root, side.area, [255; 3])?;
    let start = (-side.area.left, -side.area.top);
    let colored = fill(white, moved(side.colored, start), FRAME_COLOR)?;
    for window in [colored, white] {
        connection.map_window(window).map_err(failed)?;
    }
    Ok(())
}
