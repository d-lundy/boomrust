//! macOS sends an app that is opened again to one of its windows. Windows just starts it again.

use super::MainThread;

pub fn when_opened_again(_: MainThread, _: fn()) {}
