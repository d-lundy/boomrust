//! How macOS is asked to stay awake. `pmset -g assertions` lists who asked.

use std::time::SystemTime;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

use crate::platform::awake::REASON;

/// As long as this exists, the computer stays awake. macOS also ends it when boomrust is gone.
pub struct Hold(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Hold {
    /// `with_display` also keeps the display on.
    pub fn new(with_display: bool) -> Result<Self, String> {
        let mut options = NSActivityOptions::IdleSystemSleepDisabled;
        if with_display {
            options |= NSActivityOptions::IdleDisplaySleepDisabled;
        }
        let reason = NSString::from_str(REASON);
        let activity =
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &reason);
        Ok(Self(activity))
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // SAFETY: it comes from the method above, and is ended only once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// Runs `work` on the main thread at this time of day, or as soon as the computer wakes up after it.
pub fn call_at(time: SystemTime, work: impl FnOnce() + Send + 'static) {
    let left = time.duration_since(SystemTime::now()).unwrap_or_default();
    let left = i64::try_from(left.as_nanos()).unwrap_or(i64::MAX);
    let when = DispatchTime::WALLTIME_NOW.time(left);
    let _ = DispatchQueue::main().after(when, work);
}
