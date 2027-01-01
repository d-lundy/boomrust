//! What the main window has to know about Keep Awake and the timer.

use super::{awake, timer};
use crate::core::message::{Running, ToWindow};

pub fn now() -> ToWindow {
    ToWindow::Running(Running {
        awake: awake::now(),
        timer: timer::now(),
    })
}
