//! Makes sure that the desktop knows which program asks for something.
//!
//! Desktops on Wayland remember for each program what the user allowed, and which shortcut it has.
//! They know a program by the name of its systemd unit, or since version 1.20 of the portal by what
//! it says itself. A program that was started from a terminal has neither.

use std::{collections::HashMap, time::Duration};

use zbus::{Connection, OwnedVariant, Variant};

use super::bus::{self, APP_ID};

/// Moves this process into a unit of its own, if it is not in one. The windows and everything else
/// that it starts stay in there.
pub fn settle() {
    let has_name = || {
        let groups = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        is_named(&groups)
    };
    if has_name() {
        return;
    }
    let me = std::process::id();
    let name = format!("app-{}-{me}.scope", escaped(APP_ID));
    let properties = [("PIDs", Variant::from(vec![me]))];
    let more: [(&str, Vec<(&str, OwnedVariant)>); 0] = [];
    let asked = bus::call(
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "StartTransientUnit",
        &(name, "fail", properties.as_slice(), more.as_slice()),
    );
    // Without systemd, only the portal's own list is left.
    if asked.is_ok() {
        for _ in 0..50 {
            if has_name() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Unit names use the dash themselves, so the one in the name is written in another way.
fn escaped(id: &str) -> String {
    id.replace('-', "\\x2d")
}

/// Whether one of these units belongs to boomrust.
fn is_named(groups: &str) -> bool {
    let units = groups.lines().flat_map(|line| line.split('/'));
    let mut units = units.filter_map(|unit| unit.strip_prefix("app-"));
    units.any(|unit| unit.contains(&escaped(APP_ID)))
}

/// Tells the portal, which has to happen before anything else. Older ones do not know this and look
/// at the unit.
pub async fn introduce(connection: &Connection) {
    let options: HashMap<&str, Variant> = HashMap::new();
    let _ = connection
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.host.portal.Registry"),
            "Register",
            &(APP_ID, options),
        )
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_boomrust_are_known() {
        let unit = "app-gnome-io.github.d\\x2dlundy.boomrust-4711.scope";
        let line = format!("0::/user.slice/user@1000.service/app.slice/{unit}");
        assert!(is_named(&line));
        assert!(is_named(&line.replace("gnome-", "")));
        for other in ["0::/", "0::/app.slice/app-org.other-1.scope", "0::/init"] {
            assert!(!is_named(other), "{other}");
        }
    }
}
