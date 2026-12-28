//! How Windows is asked to stay awake. `powercfg /requests` lists who asked.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::{
            Power::{
                POWER_REQUEST_TYPE, PowerCreateRequest, PowerRequestDisplayRequired,
                PowerRequestSystemRequired, PowerSetRequest,
            },
            SystemServices::POWER_REQUEST_CONTEXT_VERSION,
            Threading::{
                CreateWaitableTimerW, INFINITE, POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                REASON_CONTEXT, REASON_CONTEXT_0, SetWaitableTimer, WaitForSingleObject,
            },
        },
    },
    core::{Owned, PWSTR},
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

/// Runs `work` on the main thread at this time of day, or as soon as the computer wakes up after it.
pub fn call_at(time: SystemTime, work: impl FnOnce() + Send + 'static) {
    // One that is not needed any more ends with its time, and `work` finds out that nothing is left to do.
    std::thread::spawn(move || {
        if wait_until(time).is_err() {
            let left = time.duration_since(SystemTime::now()).unwrap_or_default();
            std::thread::sleep(left + MOMENT);
        }
        events::run_soon(work);
    });
}

/// So that it is not too early after rounding.
const MOMENT: Duration = Duration::from_millis(20);

/// Other timers count how long something takes, and stand still while the computer sleeps. This one
/// knows the time of day, and follows when somebody sets the clock.
fn wait_until(time: SystemTime) -> windows::core::Result<()> {
    let due = windows_time(time + MOMENT);
    // SAFETY: the timer is closed only after the wait, and no function is given. It does not wake the
    // computer.
    unsafe {
        let timer = Owned::new(CreateWaitableTimerW(None, true, None)?);
        SetWaitableTimer(*timer, &due, 0, None, None, false)?;
        if WaitForSingleObject(*timer, INFINITE) == WAIT_OBJECT_0 {
            Ok(())
        } else {
            Err(windows::core::Error::from_thread())
        }
    }
}

/// In steps of 100 nanoseconds since 1601. Less than zero would mean a length of time.
fn windows_time(time: SystemTime) -> i64 {
    const UNTIL_1970: Duration = Duration::from_secs(11_644_473_600);
    let time = time.duration_since(UNIX_EPOCH).unwrap_or_default() + UNTIL_1970;
    i64::try_from(time.as_nanos() / 100).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_until_a_time_of_day() {
        assert_eq!(windows_time(UNIX_EPOCH), 116_444_736_000_000_000);
        let start = SystemTime::now();
        // Long over, as after a night of sleep.
        wait_until(UNIX_EPOCH).unwrap();
        let time = SystemTime::now() + Duration::from_millis(300);
        wait_until(time).unwrap();
        assert!(SystemTime::now() >= time);
        assert!(start.elapsed().unwrap() < Duration::from_secs(20));
    }
}
