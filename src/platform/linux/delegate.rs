use super::MainThread;

/// Starting boomrust again always starts a new process here, which passes the request on.
pub fn when_opened_again(_: MainThread, _: fn()) {}
