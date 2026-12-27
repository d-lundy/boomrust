//! The clipboard of desktops with `data-control`, which works without a window. GNOME has none of
//! that, but passes on what is copied through its X11 support.

use std::{
    fs::File,
    io::{Read, Write},
    os::fd::{AsFd, OwnedFd},
    time::Duration,
};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
    },
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::{self, ZwlrDataControlManagerV1},
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

use super::{failed, silent};
use crate::core::files;

#[derive(Default)]
struct State {
    /// What is copied, and in which formats.
    copied: Option<ZwlrDataControlOfferV1>,
    offers: Vec<(ZwlrDataControlOfferV1, Vec<String>)>,
    /// What this process gives to others.
    bytes: Vec<u8>,
    /// Something else was copied.
    is_over: bool,
}

struct Board {
    connection: Connection,
    queue: EventQueue<State>,
    manager: ZwlrDataControlManagerV1,
    device: ZwlrDataControlDeviceV1,
    state: State,
}

/// `None` if this desktop has no such clipboard.
fn connect() -> Option<Board> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
    let handle = queue.handle();
    let manager: ZwlrDataControlManagerV1 = globals.bind(&handle, 1..=2, ()).ok()?;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).ok()?;
    let device = manager.get_data_device(&seat, &handle, ());
    Some(Board {
        connection,
        queue,
        manager,
        device,
        state: State::default(),
    })
}

/// Hands over the bytes until something else is copied. `ready` runs once others can ask.
/// `None` if this desktop has no such clipboard.
pub fn serve(kinds: &[&str], bytes: &[u8], ready: impl Fn()) -> Option<Result<(), String>> {
    let mut board = connect()?;
    board.state.bytes = bytes.to_vec();
    let source = board.manager.create_data_source(&board.queue.handle(), ());
    for kind in kinds {
        source.offer((*kind).to_owned());
    }
    board.device.set_selection(Some(&source));
    let mut wait = move || {
        board.queue.roundtrip(&mut board.state).map_err(failed)?;
        ready();
        while !board.state.is_over {
            board
                .queue
                .blocking_dispatch(&mut board.state)
                .map_err(failed)?;
        }
        Ok(())
    };
    Some(wait())
}

/// What is copied, in the first of these formats that there is. The outer `None` means that this
/// desktop has no such clipboard.
pub fn read(kinds: &[&str]) -> Option<Result<Option<Vec<u8>>, String>> {
    let mut board = connect()?;
    if board.queue.roundtrip(&mut board.state).is_err() {
        return None;
    }
    let state = &board.state;
    let offered = state.copied.as_ref().and_then(|copied| {
        let mut offers = state.offers.iter();
        offers.find(|(offer, _)| offer == copied)
    });
    let Some((offer, known)) = offered else {
        return Some(Ok(None));
    };
    let Some(kind) = kinds.iter().find(|kind| known.iter().any(|k| k == *kind)) else {
        return Some(Ok(None));
    };
    let read = || {
        let (reader, writer) = std::io::pipe().map_err(|error| files::reason(&error))?;
        offer.receive((*kind).to_owned(), writer.as_fd());
        board.connection.flush().map_err(failed)?;
        // Only the other program has it open now, so the end comes when it is done.
        drop(writer);
        all_of(OwnedFd::from(reader))
    };
    Some(read().map(Some))
}

/// Reads until the end, but does not wait for a program that hangs.
fn all_of(from: OwnedFd) -> Result<Vec<u8>, String> {
    const LONGEST_WAIT: Duration = Duration::from_secs(3);
    /// More than any picture that boomrust can open.
    const MOST: usize = 1 << 30;
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 * 1024];
    let mut file = File::from(from);
    loop {
        use std::os::fd::AsRawFd;
        let mut wait = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: this is one valid entry, and the file is open.
        if unsafe { libc::poll(&mut wait, 1, LONGEST_WAIT.as_millis() as i32) } <= 0 {
            return Err("The program that copied this does not answer.".into());
        }
        match file.read(&mut part) {
            Ok(0) => return Ok(bytes),
            Ok(count) => bytes.extend_from_slice(&part[..count]),
            Err(error) => return Err(files::reason(&error)),
        }
        if bytes.len() > MOST {
            return Err("What is copied is too large.".into());
        }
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

impl Dispatch<ZwlrDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_data_control_device_v1::Event;
        match event {
            Event::DataOffer { id } => state.offers.push((id, Vec::new())),
            Event::Selection { id } => {
                state.copied = id;
                let copied = state.copied.clone();
                state.offers.retain(|(offer, _)| {
                    let is_it = Some(offer) == copied.as_ref();
                    if !is_it {
                        offer.destroy();
                    }
                    is_it
                });
            }
            Event::Finished => state.is_over = true,
            _ => {}
        }
    }

    event_created_child!(State, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for State {
    fn event(
        state: &mut Self,
        offer: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event
            && let Some((_, kinds)) = state.offers.iter_mut().find(|(known, _)| known == offer)
        {
            kinds.push(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrDataControlSourceV1,
        event: zwlr_data_control_source_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_source_v1::Event::Send { fd, .. } => {
                let bytes = state.bytes.clone();
                // A program that reads slowly must not keep others waiting.
                std::thread::spawn(move || File::from(fd).write_all(&bytes));
            }
            zwlr_data_control_source_v1::Event::Cancelled => state.is_over = true,
            _ => {}
        }
    }
}

silent! {
    State:
    WlSeat, wl_seat;
    ZwlrDataControlManagerV1, zwlr_data_control_manager_v1;
}
