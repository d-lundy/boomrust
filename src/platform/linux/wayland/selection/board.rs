//! The code for both protocols. They differ only in their names, so this file is compiled for each.

use std::{
    fs::File,
    io::Write,
    os::fd::{AsFd, OwnedFd},
    sync::Arc,
};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
    },
};

use super::{
    device::{self, Device},
    manager::{self, Manager},
    offer::{self, Offer as Copied},
    source::{self, Source},
};
use crate::{
    core::{clip::Clip, files},
    platform::linux::{
        clipboard::{Get, Offer},
        clipboard_watch::wait_for_either,
        wayland::{failed, selection::all_of, silent},
    },
};

#[derive(Default)]
struct State {
    /// What is copied, and in which formats.
    copied: Option<Copied>,
    offers: Vec<(Copied, Vec<String>)>,
    /// What this process gives to others, by its format.
    given: Vec<(String, Arc<[u8]>)>,
    /// How often something was copied.
    changes: u32,
    /// Something else was copied, or the desktop is gone.
    is_over: bool,
}

struct Board {
    connection: Connection,
    queue: EventQueue<State>,
    manager: Manager,
    device: Device,
    state: State,
}

/// `None` if this desktop has no such clipboard.
fn connect() -> Option<Board> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
    let handle = queue.handle();
    let manager: Manager = globals.bind(&handle, 1..=1, ()).ok()?;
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
pub fn serve(offers: &[Offer], ready: impl Fn()) -> Option<Result<(), String>> {
    let mut board = connect()?;
    let given = offers
        .iter()
        .map(|(kind, bytes)| ((*kind).into(), (*bytes).into()));
    board.state.given = given.collect();
    let source = board.manager.create_data_source(&board.queue.handle(), ());
    for (kind, _) in offers {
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
    let Some((offer, known)) = board.offered() else {
        return Some(Ok(None));
    };
    let Some(kind) = kinds.iter().find(|kind| known.iter().any(|k| k == *kind)) else {
        return Some(Ok(None));
    };
    Some(board.receive(offer, kind).map(Some))
}

impl Board {
    /// What is copied, and in which formats.
    fn offered(&self) -> Option<&(Copied, Vec<String>)> {
        let copied = self.state.copied.as_ref()?;
        self.state.offers.iter().find(|(offer, _)| offer == copied)
    }

    fn receive(&self, offer: &Copied, kind: &str) -> Result<Vec<u8>, String> {
        let (reader, writer) = std::io::pipe().map_err(|error| files::reason(&error))?;
        offer.receive(kind.to_owned(), writer.as_fd());
        self.connection.flush().map_err(failed)?;
        // Only the other program has it open now, so the end comes when it is done.
        drop(writer);
        all_of(OwnedFd::from(reader))
    }
}

/// Lets `choose` take what it wants. All of it belongs to one copy, even if something else is copied
/// meanwhile. `None` if this desktop has no such clipboard.
pub fn copied(choose: impl Fn(&[String], &mut Get) -> Clip) -> Option<Clip> {
    let mut board = connect()?;
    board.queue.roundtrip(&mut board.state).ok()?;
    let Some((offer, known)) = board.offered() else {
        return Some(Clip::Nothing);
    };
    Some(choose(known, &mut |kind| board.receive(offer, kind).ok()))
}

/// Whether this desktop tells a program without a window what is copied.
pub fn exists() -> bool {
    connect().is_some()
}

/// Calls `work` each time something is copied, until the other end of `stop` is closed. Tells `ready`
/// whether it listens.
pub fn watch(stop: &impl AsFd, ready: impl FnOnce(bool), work: impl Fn()) {
    let Some(mut board) = connect() else {
        return ready(false);
    };
    // What was copied before does not count.
    let is_ready = board.queue.roundtrip(&mut board.state).is_ok();
    ready(is_ready);
    board.state.changes = 0;
    while is_ready && !board.state.is_over {
        if board.queue.dispatch_pending(&mut board.state).is_err()
            || board.connection.flush().is_err()
        {
            return;
        }
        if std::mem::take(&mut board.state.changes) > 0 {
            work();
        }
        let Some(reading) = board.queue.prepare_read() else {
            continue;
        };
        if !wait_for_either(&reading.connection_fd(), stop) || reading.read().is_err() {
            return;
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

impl Dispatch<Device, ()> for State {
    fn event(
        state: &mut Self,
        _: &Device,
        event: device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use device::Event;
        match event {
            Event::DataOffer { id } => state.offers.push((id, Vec::new())),
            Event::Selection { id } => {
                state.copied = id;
                state.changes += u32::from(state.copied.is_some());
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

    event_created_child!(State, Device, [
        device::EVT_DATA_OFFER_OPCODE => (Copied, ()),
    ]);
}

impl Dispatch<Copied, ()> for State {
    fn event(
        state: &mut Self,
        offer: &Copied,
        event: offer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offer::Event::Offer { mime_type } = event
            && let Some((_, kinds)) = state.offers.iter_mut().find(|(known, _)| known == offer)
        {
            kinds.push(mime_type);
        }
    }
}

impl Dispatch<Source, ()> for State {
    fn event(
        state: &mut Self,
        _: &Source,
        event: source::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source::Event::Send { mime_type, fd } => {
                let given = state.given.iter().find(|(kind, _)| *kind == mime_type);
                let Some((_, bytes)) = given.cloned() else {
                    return;
                };
                // A program that reads slowly must not keep others waiting.
                std::thread::spawn(move || File::from(fd).write_all(&bytes));
            }
            source::Event::Cancelled => state.is_over = true,
            _ => {}
        }
    }
}

silent! {
    State:
    WlSeat, wl_seat;
    Manager, manager;
}
