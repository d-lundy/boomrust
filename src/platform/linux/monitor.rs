//! What Linux counts: processor, memory, disk, network, and the programs.

use std::{
    ffi::CString,
    fs,
    os::unix::ffi::OsStrExt,
    path::Path,
    time::{Duration, Instant},
};

use super::ports;
use crate::core::{
    files,
    monitor::{self, Counters, Part, Process},
};

pub fn look() -> Result<Counters, String> {
    let time = Instant::now();
    let read = |name: &str| fs::read_to_string(Path::new("/proc").join(name));
    let stat = read("stat").map_err(|error| files::reason(&error))?;
    let (busy, all) =
        monitor::linux_processor(&stat).ok_or("Linux did not say how busy the processor is.")?;
    let memory = read("meminfo").ok();
    let network = read("net/dev").unwrap_or_default();
    // Only a card has a device.
    let is_card = |name: &str| {
        Path::new("/sys/class/net")
            .join(name)
            .join("device")
            .exists()
    };
    let (received, sent) = monitor::linux_network(&network, is_card);
    // SAFETY: plain calls.
    let [page, ticks] = [libc::_SC_PAGESIZE, libc::_SC_CLK_TCK]
        .map(|what| u64::try_from(unsafe { libc::sysconf(what) }).unwrap_or(0));
    let processes = ports::processes().filter_map(|number| process(number, page, ticks));
    Ok(Counters {
        time,
        busy,
        all,
        memory: memory
            .and_then(|text| monitor::linux_memory(&text))
            .unwrap_or_default(),
        disk: disk().unwrap_or_default(),
        received,
        sent,
        processes: processes.collect(),
    })
}

/// `None` for a part of Linux itself.
fn process(number: u32, page: u64, ticks: u64) -> Option<Process> {
    let folder = Path::new("/proc").join(number.to_string());
    let read = |name| fs::read_to_string(folder.join(name)).ok();
    let stat = read("stat")?;
    let (short, busy) = monitor::linux_process(&stat)?;
    let memory = monitor::linux_pages(&read("statm")?)?.saturating_mul(page);
    // Programs of other users don't say where they are.
    let path = fs::read_link(folder.join("exe")).ok();
    let name = path.as_deref().and_then(ports::name_of);
    (memory > 0).then(|| Process {
        number,
        name: name.unwrap_or_else(|| short.into()),
        busy: Duration::from_millis(busy.saturating_mul(1000) / ticks.max(1)),
        memory,
    })
}

/// The one with the user's files.
fn disk() -> Option<Part> {
    let home = std::env::home_dir().unwrap_or("/".into());
    let path = CString::new(home.as_os_str().as_bytes()).ok()?;
    // SAFETY: the path ends with a zero, and an empty table is a valid one.
    let (result, table) = unsafe {
        let mut table: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &raw mut table), table)
    };
    let all = table.f_blocks.saturating_mul(table.f_frsize);
    let free = table.f_bavail.saturating_mul(table.f_frsize);
    (result == 0).then_some(Part {
        used: all.saturating_sub(free),
        all,
    })
}
