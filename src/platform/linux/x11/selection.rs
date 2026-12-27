//! The clipboard of X11.

use std::{
    os::fd::AsFd,
    time::{Duration, Instant},
};

use x11rb::{
    CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux,
            EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

use super::{X11, failed};
use crate::{
    core::clip::Clip,
    platform::linux::{
        clipboard::{Get, Offer},
        clipboard_watch::wait_for_either,
    },
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        INCR,
        TARGETS,
        TIMESTAMP,
        BOOMRUST_CLIPBOARD,
    }
}

/// More than this goes over in several parts, because one message has a limit.
const PART: usize = 256 * 1024;
/// Neither side may keep the other waiting.
const LONGEST_WAIT: Duration = Duration::from_secs(3);

struct Board {
    x11: X11,
    atoms: Atoms,
    window: Window,
}

impl Board {
    fn new() -> Result<Self, String> {
        let x11 = X11::connect()?;
        let connection = &x11.connection;
        let atoms = Atoms::new(connection).map_err(failed)?;
        let atoms = atoms.reply().map_err(failed)?;
        let window = connection.generate_id().map_err(failed)?;
        connection
            .create_window(
                0,
                window,
                x11.screen.root,
                -1,
                -1,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .map_err(failed)?;
        Ok(Self { x11, atoms, window })
    }

    fn atom(&self, name: &str) -> Result<Atom, String> {
        let cookie = self.x11.connection.intern_atom(false, name.as_bytes());
        Ok(cookie.map_err(failed)?.reply().map_err(failed)?.atom)
    }

    /// The time of the display server, which the rules for the clipboard ask for.
    fn time(&self) -> Result<u32, String> {
        let (window, name) = (self.window, self.atoms.BOOMRUST_CLIPBOARD);
        self.x11
            .connection
            .change_property8(PropMode::REPLACE, window, name, AtomEnum::STRING, &[])
            .map_err(failed)?;
        let until = Instant::now() + LONGEST_WAIT;
        while let Some(event) = self.x11.next_event(until)? {
            if let Event::PropertyNotify(event) = event
                && event.window == window
            {
                return Ok(event.time);
            }
        }
        Ok(CURRENT_TIME)
    }
}

/// A large copy on its way to another program.
struct Sending<'a> {
    bytes: &'a [u8],
    to: Window,
    property: Atom,
    kind: Atom,
    /// How much of it has arrived.
    done: usize,
    since: Instant,
}

/// Keeps a copy until something else is copied. Calls `ready` once others can get it.
pub fn serve(offers: &[Offer], ready: impl FnOnce()) -> Result<(), String> {
    let board = Board::new()?;
    let connection = &board.x11.connection;
    let offers: Vec<(Atom, &[u8])> = offers
        .iter()
        .map(|(kind, bytes)| Ok((board.atom(kind)?, *bytes)))
        .collect::<Result<_, String>>()?;
    let time = board.time()?;
    let clipboard = board.atoms.CLIPBOARD;
    connection
        .set_selection_owner(board.window, clipboard, time)
        .map_err(failed)?;
    let owner = connection.get_selection_owner(clipboard).map_err(failed)?;
    if owner.reply().map_err(failed)?.owner != board.window {
        return Err("Another program keeps the clipboard.".into());
    }
    ready();
    let mut sending: Vec<Sending> = Vec::new();
    // After losing the clipboard, only finish what has begun.
    let mut is_owner = true;
    while is_owner || !sending.is_empty() {
        let event = if sending.is_empty() {
            Some(connection.wait_for_event().map_err(failed)?)
        } else {
            board.x11.next_event(Instant::now() + LONGEST_WAIT)?
        };
        sending.retain(|sending| sending.since.elapsed() < LONGEST_WAIT);
        match event {
            Some(Event::SelectionClear(event)) if event.selection == clipboard => is_owner = false,
            Some(Event::SelectionRequest(request)) => {
                let (property, new) = answer(&board, &request, &offers, time)?;
                sending.extend(new);
                let done = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: request.time,
                    requestor: request.requestor,
                    selection: request.selection,
                    target: request.target,
                    property,
                };
                connection
                    .send_event(false, request.requestor, EventMask::NO_EVENT, done)
                    .map_err(failed)?;
            }
            Some(Event::PropertyNotify(event)) if event.state == Property::DELETE => {
                let at = sending
                    .iter()
                    .position(|s| s.to == event.window && s.property == event.atom);
                if let Some(at) = at {
                    let one = &mut sending[at];
                    let part = &one.bytes[one.done..one.bytes.len().min(one.done + PART)];
                    connection
                        .change_property8(PropMode::REPLACE, one.to, one.property, one.kind, part)
                        .map_err(failed)?;
                    one.done += part.len();
                    one.since = Instant::now();
                    // An empty part says that this was all.
                    if part.is_empty() {
                        let one = sending.swap_remove(at);
                        if !sending.iter().any(|other| other.to == one.to) {
                            watch_window(&board, one.to, EventMask::NO_EVENT)?;
                        }
                    }
                }
            }
            // Windows that ask can be gone before they get an answer.
            _ => {}
        }
        connection.flush().map_err(failed)?;
    }
    Ok(())
}

fn watch_window(board: &Board, window: Window, events: EventMask) -> Result<(), String> {
    let how = ChangeWindowAttributesAux::new().event_mask(events);
    let connection = &board.x11.connection;
    connection
        .change_window_attributes(window, &how)
        .map_err(failed)?;
    Ok(())
}

/// Writes what was asked for to the window that asked. Returns where it is, or nothing.
fn answer<'a>(
    board: &Board,
    request: &SelectionRequestEvent,
    offers: &[(Atom, &'a [u8])],
    time: u32,
) -> Result<(Atom, Option<Sending<'a>>), String> {
    let connection = &board.x11.connection;
    let (to, target) = (request.requestor, request.target);
    // Old programs leave the choice to boomrust.
    let property = match request.property {
        NONE => target,
        property => property,
    };
    let write32 = |kind: AtomEnum, values: &[u32]| {
        connection
            .change_property32(PropMode::REPLACE, to, property, kind, values)
            .map_err(failed)
    };
    if target == board.atoms.TARGETS {
        let mut all = vec![board.atoms.TARGETS, board.atoms.TIMESTAMP];
        all.extend(offers.iter().map(|(kind, _)| kind));
        write32(AtomEnum::ATOM, &all)?;
    } else if target == board.atoms.TIMESTAMP {
        write32(AtomEnum::INTEGER, &[time])?;
    } else if let Some((_, bytes)) = offers.iter().find(|(kind, _)| *kind == target) {
        if bytes.len() > PART {
            // Listen before the other side can answer.
            watch_window(board, to, EventMask::PROPERTY_CHANGE)?;
            let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
            connection
                .change_property32(PropMode::REPLACE, to, property, board.atoms.INCR, &[size])
                .map_err(failed)?;
            let sending = Sending {
                bytes,
                to,
                property,
                kind: target,
                done: 0,
                since: Instant::now(),
            };
            return Ok((property, Some(sending)));
        }
        connection
            .change_property8(PropMode::REPLACE, to, property, target, bytes)
            .map_err(failed)?;
    } else {
        return Ok((NONE, None));
    }
    Ok((property, None))
}

/// What is on the clipboard, in the first of these kinds that it has.
pub fn read(kinds: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let board = Board::new()?;
    let time = board.time()?;
    let offered = targets(&board, time)?;
    for kind in kinds {
        let kind = board.atom(kind)?;
        if offered.contains(&kind) {
            return ask(&board, kind, time);
        }
    }
    Ok(None)
}

/// The formats of what is copied.
fn targets(board: &Board, time: u32) -> Result<Vec<Atom>, String> {
    let offered = ask(board, board.atoms.TARGETS, time)?.unwrap_or_default();
    let offered = offered.as_chunks::<4>().0.iter();
    Ok(offered.map(|bytes| u32::from_ne_bytes(*bytes)).collect())
}

/// Lets `choose` take what it wants, all from one program.
pub fn copied(choose: impl Fn(&[String], &mut Get) -> Clip) -> Result<Clip, String> {
    let board = Board::new()?;
    let connection = &board.x11.connection;
    let owner = || {
        let owner = connection.get_selection_owner(board.atoms.CLIPBOARD);
        let owner = owner.map_err(failed)?.reply().map_err(failed)?;
        Ok::<_, String>(owner.owner)
    };
    let kinds = |time| {
        let mut kinds = Vec::new();
        for kind in targets(&board, time)? {
            // A program can offer numbers that mean nothing.
            let name = connection.get_atom_name(kind).map_err(failed)?.reply();
            kinds.extend(name.map(|name| String::from_utf8_lossy(&name.name).into_owned()));
        }
        Ok::<_, String>(kinds)
    };
    let (time, before) = (board.time()?, owner()?);
    let offered = kinds(time)?;
    let found = choose(&offered, &mut |kind| {
        let kind = board.atom(kind).ok()?;
        ask(&board, kind, time).ok().flatten()
    });
    // Something else came in between, and that can be a secret.
    if owner()? != before || kinds(board.time()?)? != offered {
        return Ok(Clip::Nothing);
    }
    Ok(found)
}

/// Calls `work` each time something is copied, until the other end of `stop` is closed. Tells `ready`
/// whether it listens.
pub fn watch(stop: &impl AsFd, ready: impl FnOnce(bool), work: impl Fn()) {
    let listen = || {
        let board = Board::new()?;
        let connection = &board.x11.connection;
        // It has to know which version boomrust speaks before anything else.
        connection
            .xfixes_query_version(5, 0)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let changes = SelectionEventMask::SET_SELECTION_OWNER;
        connection
            .xfixes_select_selection_input(board.window, board.atoms.CLIPBOARD, changes)
            .map_err(failed)?
            .check()
            .map_err(failed)?;
        Ok::<_, String>(board)
    };
    let board = listen();
    ready(board.is_ok());
    let Ok(board) = board else {
        return;
    };
    let connection = &board.x11.connection;
    loop {
        match connection.poll_for_event() {
            Ok(Some(Event::XfixesSelectionNotify(event))) if event.owner != NONE => work(),
            Ok(Some(_)) => {}
            Ok(None) if wait_for_either(connection.stream(), stop) => {}
            _ => return,
        }
    }
}

fn ask(board: &Board, target: Atom, time: u32) -> Result<Option<Vec<u8>>, String> {
    /// As much as the largest picture has.
    const MOST: usize = crate::core::picture::MAX_PIXELS as usize * 4;
    let connection = &board.x11.connection;
    let property = board.atoms.BOOMRUST_CLIPBOARD;
    connection
        .convert_selection(board.window, board.atoms.CLIPBOARD, target, property, time)
        .map_err(failed)?;
    connection.flush().map_err(failed)?;
    let mut until = Instant::now() + LONGEST_WAIT;
    // `Some` while the parts of a large copy arrive.
    let mut parts: Option<Vec<u8>> = None;
    while let Some(event) = board.x11.next_event(until)? {
        match event {
            Event::SelectionNotify(event) if event.target == target => {
                if event.property == NONE {
                    return Ok(None);
                }
                let (kind, bytes) = take(board, property)?;
                if kind != board.atoms.INCR {
                    return Ok(Some(bytes));
                }
                parts = Some(Vec::new());
            }
            Event::PropertyNotify(event)
                if event.atom == property && event.state == Property::NEW_VALUE =>
            {
                if let Some(all) = &mut parts {
                    let (_, part) = take(board, property)?;
                    if part.is_empty() {
                        return Ok(parts);
                    }
                    all.extend(part);
                    if all.len() > MOST {
                        return Err("The copy is too large.".into());
                    }
                }
            }
            _ => continue,
        }
        until = Instant::now() + LONGEST_WAIT;
    }
    Err("The program with the copy does not answer.".into())
}

/// Reads a property and deletes it, which asks for the next part.
fn take(board: &Board, property: Atom) -> Result<(Atom, Vec<u8>), String> {
    let most = board.x11.connection.maximum_request_bytes() / 4;
    let mut all = Vec::new();
    loop {
        let start = (all.len() / 4) as u32;
        let reply = board
            .x11
            .connection
            .get_property(
                true,
                board.window,
                property,
                AtomEnum::ANY,
                start,
                most as u32,
            )
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        all.extend(reply.value);
        if reply.bytes_after == 0 {
            return Ok((reply.type_, all));
        }
    }
}
