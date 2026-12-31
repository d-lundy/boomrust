//! Moves the window in front, which belongs to another program. Only X11 lets a program do that.

use super::{
    permission::Permission,
    system,
    x11::{X11, front},
};
pub use front::{Front, Id};

/// Why this can't work here.
pub fn problem() -> Option<&'static str> {
    system::has_wayland()
        .then_some("Not possible here: on Wayland, no program can move the windows of others")
}

/// Whether the user has to allow it at all.
pub const fn needs_permission() -> bool {
    false
}

pub fn permission() -> Permission {
    Permission::Granted
}

pub fn ask() {}

pub fn find() -> Result<Front, String> {
    // Programs for X11 also run on Wayland, but not the others.
    if let Some(problem) = problem() {
        return Err(problem.into());
    }
    front::find(X11::connect()?)
}
