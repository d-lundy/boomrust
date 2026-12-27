//! The clipboard of X11.

use std::time::{Duration, Instant};

use x11rb::{
    CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux,
            EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

use super::{X11, failed};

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
struct Sending {
    to: Window,
    property: Atom,
    kind: Atom,
    /// How much of it has arrived.
    done: usize,
    since: Instant,
}

/// Keeps a copy until something else is copied. Calls `ready` once others can get it.
pub fn serve(kinds: &[&str], bytes: &[u8], ready: impl FnOnce()) -> Result<(), String> {
    let board = Board::new()?;
    let connection = &board.x11.connection;
    let kinds: Vec<Atom> = kinds
        .iter()
        .map(|kind| board.atom(kind))
        .collect::<Result<_, _>>()?;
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
                let (property, new) = answer(&board, &request, &kinds, bytes, time)?;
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
                    let part = &bytes[one.done..bytes.len().min(one.done + PART)];
                    connection
                        .change_property8(PropMode::REPLACE, one.to, one.property, one.kind, part)
                        .map_err(failed)?;
                    one.done += part.len();
                    one.since = Instant::now();
                    // An empty part says that this was all.
                    if part.is_empty() {
                        let one = sending.swap_remove(at);
                        if !sending.iter().any(|other| other.to == one.to) {
                            watch(&board, one.to, EventMask::NO_EVENT)?;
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

fn watch(board: &Board, window: Window, events: EventMask) -> Result<(), String> {
    let how = ChangeWindowAttributesAux::new().event_mask(events);
    let connection = &board.x11.connection;
    connection
        .change_window_attributes(window, &how)
        .map_err(failed)?;
    Ok(())
}

/// Writes what was asked for to the window that asked. Returns where it is, or nothing.
fn answer(
    board: &Board,
    request: &SelectionRequestEvent,
    kinds: &[Atom],
    bytes: &[u8],
    time: u32,
) -> Result<(Atom, Option<Sending>), String> {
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
        all.extend(kinds);
        write32(AtomEnum::ATOM, &all)?;
    } else if target == board.atoms.TIMESTAMP {
        write32(AtomEnum::INTEGER, &[time])?;
    } else if !kinds.contains(&target) {
        return Ok((NONE, None));
    } else if bytes.len() <= PART {
        connection
            .change_property8(PropMode::REPLACE, to, property, target, bytes)
            .map_err(failed)?;
    } else {
        // Listen before the other side can answer.
        watch(board, to, EventMask::PROPERTY_CHANGE)?;
        let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        connection
            .change_property32(PropMode::REPLACE, to, property, board.atoms.INCR, &[size])
            .map_err(failed)?;
        let sending = Sending {
            to,
            property,
            kind: target,
            done: 0,
            since: Instant::now(),
        };
        return Ok((property, Some(sending)));
    }
    Ok((property, None))
}

/// What is on the clipboard, in the first of these kinds that it has.
pub fn read(kinds: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let board = Board::new()?;
    let time = board.time()?;
    let Some(offered) = ask(&board, board.atoms.TARGETS, time)? else {
        return Ok(None);
    };
    let offered: Vec<Atom> = offered
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| u32::from_ne_bytes(*bytes))
        .collect();
    for kind in kinds {
        let kind = board.atom(kind)?;
        if offered.contains(&kind) {
            return ask(&board, kind, time);
        }
    }
    Ok(None)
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
