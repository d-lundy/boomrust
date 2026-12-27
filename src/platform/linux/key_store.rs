//! Keeps the key of a saved clipboard history in the Secret Service, the store for passwords that GNOME,
//! KDE and others have. Written against its published interface.

use std::{collections::HashMap, sync::OnceLock};

use futures_lite::StreamExt;
use serde::Serialize;
use zbus::{DynamicType, MatchRule, Message, MessageStream, ObjectPath, Variant, message::Type};

use super::{bus, system};
use crate::core::vault::Key;

const SERVICE: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const NO_STORE: &str = "This desktop has no store for passwords, such as GNOME Keyring or KWallet";

const CLOSED: &str = "The store for passwords stayed closed.";

/// The session it was sent in, nothing for sessions without encryption, the secret, and its kind.
type Secret<'a> = (ObjectPath<'a>, Vec<u8>, Vec<u8>, String);

/// Why nothing can be saved here at all.
pub fn problem() -> Option<&'static str> {
    static PROBLEM: OnceLock<Option<&str>> = OnceLock::new();
    *PROBLEM.get_or_init(|| {
        let has = |method| {
            let bus = "org.freedesktop.DBus";
            let answer = bus::call(bus, "/org/freedesktop/DBus", bus, method, &());
            let names = answer.and_then(|answer| answer.body().deserialize::<Vec<String>>());
            names.is_ok_and(|names| names.iter().any(|name| name == SERVICE))
        };
        // One that runs, or one that the desktop starts when it is needed.
        (!has("ListNames") && !has("ListActivatableNames")).then_some(NO_STORE)
    })
}

/// All of these can wait for the user, if the store asks for its password.
pub fn load() -> Result<Option<Key>, String> {
    let find = || {
        let Some(item) = find()? else {
            return Ok(None);
        };
        let session = session()?;
        let answer = call(&item, "Item", "GetSecret", &ObjectPath::try_from(session)?)?;
        let body = answer.body();
        let (_, _, secret, _): Secret = body.deserialize()?;
        Ok(Key::read(&mut secret.as_slice()))
    };
    find().map_err(reason)
}

pub fn save(key: &Key) -> Result<(), String> {
    let save = || {
        let collection = collection()?;
        unlock(&collection)?;
        let session = session()?;
        let secret: Secret = (
            ObjectPath::try_from(session)?,
            Vec::new(),
            key.bytes().to_vec(),
            "application/octet-stream".into(),
        );
        let attributes = attributes();
        let mut about: HashMap<&str, Variant> = HashMap::new();
        about.insert(
            "org.freedesktop.Secret.Item.Label",
            "boomrust Clipboard History".into(),
        );
        about.insert("org.freedesktop.Secret.Item.Attributes", attributes.into());
        let answer = call(
            &collection,
            "Collection",
            "CreateItem",
            &(about, secret, true),
        )?;
        let body = answer.body();
        let (_, prompt): (ObjectPath, ObjectPath) = body.deserialize()?;
        ask(prompt.as_str()).map(drop)
    };
    save().map_err(reason)
}

pub fn forget() {
    let forget = || {
        if let Some(item) = find()? {
            let answer = call(&item, "Item", "Delete", &())?;
            let body = answer.body();
            ask(body.deserialize::<ObjectPath>()?.as_str())?;
        }
        zbus::Result::Ok(())
    };
    let _ = forget();
}

fn reason(error: zbus::Error) -> String {
    match error {
        zbus::Error::Failure(reason) => reason,
        _ if problem().is_some() => format!("{NO_STORE}."),
        _ => "The store for passwords did not answer as expected.".into(),
    }
}

/// By these, the store finds the key again. Tests have folders of their own, and so a key of their own.
fn attributes() -> HashMap<String, String> {
    let folder = system::data_folder().to_string_lossy().into_owned();
    HashMap::from([
        ("application".into(), bus::APP_ID.into()),
        ("folder".into(), folder),
    ])
}

fn call(
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl Serialize + DynamicType),
) -> zbus::Result<Message> {
    let interface = format!("org.freedesktop.Secret.{interface}");
    bus::call(SERVICE, path, &interface, method, body)
}

/// The secret goes over the user's own bus as it is. Whoever could listen there could also ask the store.
fn session() -> zbus::Result<String> {
    let answer = call(
        PATH,
        "Service",
        "OpenSession",
        &("plain", Variant::from("")),
    )?;
    let body = answer.body();
    let (_, session): (Variant, ObjectPath) = body.deserialize()?;
    Ok(session.as_str().into())
}

/// Where new secrets go. Somebody who never saved a password may have no such place yet. Then the store
/// makes one, and asks the user for its password.
fn collection() -> zbus::Result<String> {
    if let Some(path) = default_collection()? {
        return Ok(path);
    }
    let label = Variant::from("Default");
    let about = HashMap::from([("org.freedesktop.Secret.Collection.Label", label)]);
    let answer = call(PATH, "Service", "CreateCollection", &(about, "default"))?;
    let body = answer.body();
    let (path, prompt): (ObjectPath, ObjectPath) = body.deserialize()?;
    if path.as_str() != "/" {
        return Ok(path.as_str().into());
    }
    let made = match ask(prompt.as_str())? {
        Some(path) => Some(path),
        None => default_collection()?,
    };
    made.ok_or_else(|| zbus::Error::Failure(CLOSED.into()))
}

fn default_collection() -> zbus::Result<Option<String>> {
    let answer = call(PATH, "Service", "ReadAlias", &"default")?;
    let body = answer.body();
    let path: ObjectPath = body.deserialize()?;
    Ok((path.as_str() != "/").then(|| path.as_str().into()))
}

/// The key's place in the store, once it can be read.
fn find() -> zbus::Result<Option<String>> {
    let answer = call(PATH, "Service", "SearchItems", &attributes())?;
    let body = answer.body();
    let (open, locked): (Vec<ObjectPath>, Vec<ObjectPath>) = body.deserialize()?;
    if let Some(item) = open.first() {
        return Ok(Some(item.as_str().into()));
    }
    let Some(item) = locked.first() else {
        return Ok(None);
    };
    unlock(item.as_str())?;
    Ok(Some(item.as_str().into()))
}

/// The store may ask for its password.
fn unlock(path: &str) -> zbus::Result<()> {
    let answer = call(
        PATH,
        "Service",
        "Unlock",
        &vec![ObjectPath::try_from(path)?],
    )?;
    let body = answer.body();
    let (_, prompt): (Vec<ObjectPath>, ObjectPath) = body.deserialize()?;
    ask(prompt.as_str()).map(drop)
}

/// Lets the store ask the user, if it wants to, and waits for the answer. If something was made, it
/// returns where that is.
fn ask(prompt: &str) -> zbus::Result<Option<String>> {
    const INTERFACE: &str = "org.freedesktop.Secret.Prompt";
    if prompt == "/" {
        return Ok(None);
    }
    let connection = bus::session()?;
    let (is_dismissed, made) = zbus::block_on(async {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(INTERFACE)
            .member("Completed")
            .path(prompt)
            .build()?;
        // The answer can be there before the call returns, so listen first.
        let mut answers = MessageStream::for_match_rule(rule, &connection, None).await?;
        connection
            .call_method(Some(SERVICE), prompt, Some(INTERFACE), "Prompt", &"")
            .await?;
        let answer = answers.next().await.ok_or(zbus::Error::InvalidReply)??;
        let body = answer.body();
        let (is_dismissed, made): (bool, Variant) = body.deserialize()?;
        let made = made.downcast_ref::<ObjectPath>();
        zbus::Result::Ok((is_dismissed, made.ok().map(|path| path.as_str().to_owned())))
    })?;
    if is_dismissed {
        return Err(zbus::Error::Failure(CLOSED.into()));
    }
    Ok(made)
}
