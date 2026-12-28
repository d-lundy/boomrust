//! What macOS counts: processor, memory, disk, network, and the programs of this user.

use std::{
    ffi::{CStr, CString},
    os::unix::ffi::OsStrExt,
    ptr::null_mut,
    time::{Duration, Instant},
};

use super::ports;
use crate::core::monitor::{Counters, Part, Process};

pub fn look() -> Result<Counters, String> {
    let time = Instant::now();
    let (busy, all) = processor().ok_or("macOS did not say how busy the processor is.")?;
    let (received, sent) = network().unwrap_or_default();
    Ok(Counters {
        time,
        busy,
        all,
        memory: memory().unwrap_or_default(),
        disk: disk().unwrap_or_default(),
        received,
        sent,
        processes: ports::processes().into_iter().filter_map(process).collect(),
    })
}

/// One of the tables of the kernel. `T` has to be the one that belongs to `kind`.
fn table<T: Copy>(kind: i32) -> Option<T> {
    // SAFETY: both kinds of table consist of numbers.
    let mut table: T = unsafe { std::mem::zeroed() };
    let mut length = (size_of::<T>() / size_of::<i32>()) as u32;
    // SAFETY: the table is as long as said. The right to ask is given back, or each look would keep one.
    let result = unsafe {
        let host = mach_host_self();
        let result = libc::host_statistics64(host, kind, (&raw mut table).cast(), &mut length);
        mach_port_deallocate(mach_task_self_, host);
        result
    };
    (result == 0).then_some(table)
}

// The `libc` library has these too, but wants another library to be used for them.
unsafe extern "C" {
    static mach_task_self_: libc::mach_port_t;
    fn mach_host_self() -> libc::mach_port_t;
    fn mach_port_deallocate(task: libc::mach_port_t, name: libc::mach_port_t) -> i32;
    /// A `struct` of two numbers.
    fn mach_timebase_info(scale: *mut [u32; 2]) -> i32;
}

fn processor() -> Option<(u64, u64)> {
    let table: libc::host_cpu_load_info = table(libc::HOST_CPU_LOAD_INFO)?;
    let all = table.cpu_ticks.iter().map(|ticks| u64::from(*ticks)).sum();
    let idle = u64::from(table.cpu_ticks[libc::CPU_STATE_IDLE as usize]);
    Some((all - idle, all))
}

/// Counted as Activity Monitor does: files that macOS only remembers are free.
fn memory() -> Option<Part> {
    let table: libc::vm_statistics64 = table(libc::HOST_VM_INFO64)?;
    let apps = u64::from(table.internal_page_count).saturating_sub(table.purgeable_count.into());
    let pages = apps + u64::from(table.wire_count) + u64::from(table.compressor_page_count);
    // SAFETY: plain calls.
    let [page, count] = [libc::_SC_PAGESIZE, libc::_SC_PHYS_PAGES]
        .map(|what| u64::try_from(unsafe { libc::sysconf(what) }).unwrap_or(0));
    Some(Part {
        used: pages * page,
        all: count * page,
    })
}

/// The one with the user's files. The root is only macOS itself.
fn disk() -> Option<Part> {
    let path = CString::new(std::env::home_dir()?.as_os_str().as_bytes()).ok()?;
    // SAFETY: the path ends with a zero, and an empty table is a valid one.
    let (result, table) = unsafe {
        let mut table: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &raw mut table), table)
    };
    let all = u64::from(table.f_blocks) * table.f_frsize;
    let free = u64::from(table.f_bavail) * table.f_frsize;
    (result == 0).then_some(Part {
        used: all.saturating_sub(free),
        all,
    })
}

/// Received and sent, by cards only. What goes through a tunnel or comes from a virtual machine goes
/// through one of them as well.
fn network() -> Option<(u64, u64)> {
    const ETHERNET: u8 = 6;
    let mut question = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
    let mut ask = |to: *mut libc::c_void, length: &mut usize| {
        // SAFETY: the buffer is as long as said, or there is none, and then macOS only says how long it
        // has to be.
        let count = question.len() as u32;
        unsafe { libc::sysctl(question.as_mut_ptr(), count, to, length, null_mut(), 0) == 0 }
    };
    let mut length = 0;
    ask(null_mut(), &mut length).then_some(())?;
    // One can be added in between.
    length += 4096;
    let mut data = vec![0u8; length];
    ask(data.as_mut_ptr().cast(), &mut length).then_some(())?;
    let mut rest = data.get(..length)?;
    let mut sum = (0u64, 0u64);
    // Each entry begins with its length and has its kind in the fourth byte.
    while let Some(size) = rest.first_chunk().map(|bytes| u16::from_ne_bytes(*bytes)) {
        let Some(entry) = rest
            .get(..usize::from(size))
            .filter(|entry| entry.len() > 3)
        else {
            break;
        };
        if i32::from(entry[3]) == libc::RTM_IFINFO2 && entry.len() >= size_of::<libc::if_msghdr2>()
        {
            // SAFETY: it is long enough, and consists of numbers. It may start anywhere.
            let about: libc::if_msghdr2 =
                unsafe { entry.as_ptr().cast::<libc::if_msghdr2>().read_unaligned() };
            let table = about.ifm_data;
            if table.ifi_type == ETHERNET && !is_virtual(about.ifm_index) {
                sum.0 = sum.0.saturating_add(table.ifi_ibytes);
                sum.1 = sum.1.saturating_add(table.ifi_obytes);
            }
        }
        rest = &rest[usize::from(size)..];
    }
    Some(sum)
}

/// macOS gives the connections of virtual machines the same kind as a card. Only the name tells.
fn is_virtual(number: u16) -> bool {
    let mut name = [0u8; libc::IF_NAMESIZE];
    // SAFETY: the name has the room that the call asks for.
    let found = unsafe { libc::if_indextoname(number.into(), name.as_mut_ptr().cast()) };
    let name = CStr::from_bytes_until_nul(&name).unwrap_or_default();
    !found.is_null() && is_virtual_name(name.to_bytes())
}

fn is_virtual_name(name: &[u8]) -> bool {
    name.starts_with(b"vmenet") || name.starts_with(b"feth")
}

/// `None` for a program of somebody else, because macOS says nothing about it.
fn process(number: i32) -> Option<Process> {
    // SAFETY: an empty table is a valid one, and it is the one of this version.
    let (result, table) = unsafe {
        let mut table: libc::rusage_info_v4 = std::mem::zeroed();
        let to = (&raw mut table).cast();
        (
            libc::proc_pid_rusage(number, libc::RUSAGE_INFO_V4, to),
            table,
        )
    };
    let name = (result == 0).then(|| ports::name(number))?;
    let ticks = table.ri_user_time.saturating_add(table.ri_system_time);
    (!name.is_empty()).then(|| Process {
        number: number as u32,
        name,
        busy: from_ticks(ticks),
        memory: table.ri_phys_footprint,
    })
}

/// macOS counts these times in the ticks of the computer's clock.
fn from_ticks(ticks: u64) -> Duration {
    let mut scale = [0; 2];
    // SAFETY: a plain call.
    unsafe { mach_timebase_info(&mut scale) };
    let [up, down] = scale.map(u128::from);
    Duration::from_nanos((u128::from(ticks) * up / down.max(1)) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_machine_is_not_a_card() {
        assert!(is_virtual_name(b"vmenet0"));
        assert!(is_virtual_name(b"feth1"));
        assert!(!is_virtual_name(b"en0"));
        assert!(!is_virtual(0));
    }
}
