//! D-Bus, on which the parts of a desktop talk to each other.

use std::{
    collections::HashMap,
    future::poll_fn,
    pin::pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
    time::Duration,
};

use futures_lite::StreamExt;
use serde::Serialize;
use zbus::{
    Connection, DynamicType, MatchRule, Message, MessageStream, OwnedVariant, Variant, connection,
    message::Type,
};

/// Also the name of the `.desktop` file and of the icon.
pub const APP_ID: &str = "io.github.d-lundy.boomrust";

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

pub type Options<'a> = HashMap<&'a str, Variant<'a>>;
pub type Results = HashMap<String, OwnedVariant>;

/// The one connection of this process.
pub fn session() -> zbus::Result<Connection> {
    /// Programs that hang must not take boomrust with them.
    const LONGEST_WAIT: Duration = Duration::from_secs(10);
    static OPEN: Mutex<Option<Connection>> = Mutex::new(None);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(connection) = open.as_ref().filter(|open| !open.is_closed()) {
        return Ok(connection.clone());
    }
    let builder = connection::Builder::session().method_timeout(LONGEST_WAIT);
    let connection = zbus::block_on(builder.build())?;
    *open = Some(connection.clone());
    Ok(connection)
}

/// The same, once the portal knows which program this is. Captures without the portal don't need it.
fn portal_session() -> zbus::Result<Connection> {
    static KNOWN: Mutex<Option<String>> = Mutex::new(None);
    let connection = session()?;
    if super::system::has_wayland() {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let me = connection.unique_name().map(|name| name.to_string());
        if *known != me {
            zbus::block_on(super::identity::introduce(&connection));
            *known = me;
        }
    }
    Ok(connection)
}

/// Calls a method, and waits for the answer.
pub fn call(
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl Serialize + DynamicType),
) -> zbus::Result<Message> {
    let connection = session()?;
    zbus::block_on(connection.call_method(Some(service), path, Some(interface), method, body))
}

/// Calls a method of the portal, which answers at once.
pub fn portal(
    interface: &str,
    method: &str,
    body: &(impl Serialize + DynamicType),
) -> zbus::Result<Message> {
    let interface = format!("org.freedesktop.portal.{interface}");
    let connection = portal_session()?;
    let interface = Some(interface.as_str());
    let answer = connection.call_method(Some(PORTAL), PORTAL_PATH, interface, method, body);
    zbus::block_on(answer)
}

/// Ends something that the portal has kept open for boomrust.
pub fn close_session(path: &str) -> zbus::Result<()> {
    call(PORTAL, path, "org.freedesktop.portal.Session", "Close", &()).map(drop)
}

/// Which version of an interface the portal has. `None` if it does not have it.
pub fn portal_version(interface: &str) -> Option<u32> {
    portal_number(interface, "version")
}

/// A property of the portal that is a number.
pub fn portal_number(interface: &str, name: &str) -> Option<u32> {
    let connection = portal_session().ok()?;
    let wanted = (format!("org.freedesktop.portal.{interface}"), name);
    let answer = connection.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &wanted,
    );
    let answer = zbus::block_on(answer).ok()?;
    let number: OwnedVariant = answer.body().deserialize().ok()?;
    number.try_into().ok()
}

/// What the user or the desktop said to a request.
pub enum Answer {
    Yes(Results),
    Cancelled,
    /// The desktop refused, without a reason.
    No,
}

/// A new name for a request or a session.
pub fn token() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("boomrust_{}_{number}", std::process::id())
}

/// Calls a method of the portal that asks the user, and waits as long as that takes. `body` gets
/// the options with the name of the request.
pub fn ask_portal<'a, B: Serialize + DynamicType>(
    interface: &str,
    method: &str,
    mut options: Options<'a>,
    body: impl FnOnce(Options<'a>) -> B,
) -> zbus::Result<Answer> {
    let connection = portal_session()?;
    let token = token();
    let me = connection.unique_name().map(|name| name.to_string());
    let me = me.unwrap_or_default().replace(':', "").replace('.', "_");
    let path = format!("{PORTAL_PATH}/request/{me}/{token}");
    options.insert("handle_token", token.into());
    zbus::block_on(async {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .member("Response")
            .path(path.as_str())
            .build()?;
        // The answer can be there before the call returns, so listen first.
        let mut answers = MessageStream::for_match_rule(rule, &connection, None).await?;
        let interface = format!("org.freedesktop.portal.{interface}");
        let body = body(options);
        connection
            .call_method(
                Some(PORTAL),
                PORTAL_PATH,
                Some(interface.as_str()),
                method,
                &body,
            )
            .await?;
        let answer = answers.next().await.ok_or(zbus::Error::InvalidReply)??;
        let (code, results): (u32, Results) = answer.body().deserialize()?;
        Ok(match code {
            0 => Answer::Yes(results),
            1 => Answer::Cancelled,
            _ => Answer::No,
        })
    })
}

/// Runs `found` on a thread of its own for every signal like this, until the result is dropped.
pub fn listen(
    rule: MatchRule<'static>,
    found: impl Fn(Message) + Send + 'static,
) -> zbus::Result<Listening> {
    let connection = session()?;
    let mut signals = zbus::block_on(MessageStream::for_match_rule(rule, &connection, None))?;
    let end = Arc::new(End::default());
    let listening = Listening(end.clone());
    std::thread::spawn(move || {
        zbus::block_on(async {
            let mut ended = pin!(poll_fn(|cx| end.poll(cx)));
            while let Some(Ok(message)) =
                futures_lite::future::or(ended.as_mut(), signals.next()).await
            {
                found(message);
            }
        });
    });
    Ok(listening)
}

/// Ends the thread that listens when it is dropped.
pub struct Listening(Arc<End>);

impl Listening {
    pub fn until_the_end(self) {
        std::mem::forget(self);
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        let mut state = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = true;
        if let Some(waker) = state.1.take() {
            waker.wake();
        }
    }
}

/// Whether listening is over, and who wants to know.
#[derive(Default)]
struct End(Mutex<(bool, Option<Waker>)>);

impl End {
    fn poll<T>(&self, cx: &Context) -> Poll<Option<T>> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            return Poll::Ready(None);
        }
        state.1 = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// A path as the desktop writes it.
pub fn to_uri(path: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Only for files on this computer.
pub fn from_uri(uri: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = uri.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut letters = path.bytes();
    while let Some(letter) = letters.next() {
        bytes.push(if letter == b'%' {
            let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
            let (high, low) = (digit(letters.next())?, digit(letters.next())?);
            (high * 16 + low) as u8
        } else {
            letter
        });
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn paths_survive(path in "/[^\0]{0,30}", any in ".{0,30}") {
            prop_assert_eq!(from_uri(&to_uri(Path::new(&path))), Some(PathBuf::from(&path)));
            let _ = from_uri(&any);
            let _ = from_uri(&format!("file://{any}"));
        }
    }

    #[test]
    fn only_whole_addresses_of_files_are_paths() {
        assert_eq!(from_uri("file://host/a%20b"), Some("/a b".into()));
        for wrong in ["https://a/b", "file://", "file:///a%2", "file:///a%zz"] {
            assert_eq!(from_uri(wrong), None, "{wrong}");
        }
    }
}
