//! How Windows is asked to stay awake. `powercfg /requests` lists who asked.

use std::time::SystemTime;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            Power::{
                POWER_REQUEST_TYPE, PowerCreateRequest, PowerRequestDisplayRequired,
                PowerRequestSystemRequired, PowerSetRequest,
            },
            SystemServices::POWER_REQUEST_CONTEXT_VERSION,
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
    },
    core::PWSTR,
};

use super::{events, system::wide};
use crate::platform::awake::REASON;

/// As long as this exists, the computer stays awake. Windows also ends it when boomrust is gone.
pub struct Hold(HANDLE);

impl Hold {
    /// `with_display` also keeps the display on.
    pub fn new(with_display: bool) -> Result<Self, String> {
        let failed = |error: windows::core::Error| {
            format!("Windows did not agree to stay awake: {}", error.message())
        };
        let mut reason = wide(REASON);
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        // SAFETY: the text ends with a zero and lives until Windows has copied it.
        let hold = Self(unsafe { PowerCreateRequest(&context) }.map_err(failed)?);
        let display = with_display.then_some(PowerRequestDisplayRequired);
        let kinds: [Option<POWER_REQUEST_TYPE>; 2] = [Some(PowerRequestSystemRequired), display];
        for kind in kinds.into_iter().flatten() {
            // SAFETY: the handle is from above.
            unsafe { PowerSetRequest(hold.0, kind) }.map_err(failed)?;
        }
        Ok(hold)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // SAFETY: the handle is from above. Closing it takes back what it asked for.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Runs `work` on the main thread at this time of day, or a moment after the computer wakes up.
pub fn call_at(time: SystemTime, work: impl FnOnce() + 'static) {
    let left = time.duration_since(SystemTime::now()).unwrap_or_default();
    // A moment later, so that it is not too early after rounding.
    let left = left.as_millis().saturating_add(20);
    // SetTimer takes no more than this. Whoever asked looks at the time, and asks again.
    events::after(left.min(0x7FFF_FFFF) as u32, work);
}
