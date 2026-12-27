//! Windows lets every program see the screen, so there is nothing to ask for.

/// Whether the user has to allow captures at all.
pub const fn is_needed() -> bool {
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Granted,
    NeedsRestart,
    Missing,
}

pub fn granted() -> bool {
    true
}

pub fn check() -> Permission {
    Permission::Granted
}

pub fn request() {}
