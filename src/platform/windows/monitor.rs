//! What Windows counts: processor, memory, disk, network, and the programs.

use std::{
    ptr::NonNull,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::FILETIME,
        NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            ProcessStatus::{EnumProcesses, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetProcessTimes, GetSystemTimes, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::HSTRING,
};

use super::ports;
use crate::core::monitor::{Counters, Part, Process};

pub fn look() -> Result<Counters, String> {
    let time = Instant::now();
    let (busy, all) = processor().map_err(|error| error.message())?;
    let (received, sent) = network().unwrap_or_default();
    Ok(Counters {
        time,
        busy,
        all,
        memory: memory().unwrap_or_default(),
        disk: disk().unwrap_or_default(),
        received,
        sent,
        processes: numbers().into_iter().filter_map(process).collect(),
    })
}

/// In steps of 100 nanoseconds.
fn steps(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn processor() -> windows::core::Result<(u64, u64)> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: all three live as long as the call.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }?;
    // Doing nothing counts as time in the kernel.
    let all = steps(kernel) + steps(user);
    Ok((all.saturating_sub(steps(idle)), all))
}

fn memory() -> Option<Part> {
    let mut table = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: it knows its own length.
    unsafe { GlobalMemoryStatusEx(&mut table) }.ok()?;
    Some(Part {
        used: table.ullTotalPhys.saturating_sub(table.ullAvailPhys),
        all: table.ullTotalPhys,
    })
}

/// The one with the user's files.
fn disk() -> Option<Part> {
    let home = HSTRING::from(std::env::home_dir()?.as_path());
    let [mut free, mut all] = [0; 2];
    // SAFETY: the text ends with a zero, and both numbers live as long as the call.
    unsafe { GetDiskFreeSpaceExW(&home, Some(&mut free), Some(&mut all), None) }.ok()?;
    Some(Part {
        used: all.saturating_sub(free),
        all,
    })
}

/// Received and sent, by real cards only. Windows lists each of them several times, with filters.
fn network() -> Option<(u64, u64)> {
    const IS_CARD: u8 = 1;
    let mut table = std::ptr::null_mut();
    // SAFETY: Windows creates the table, which is freed below.
    unsafe { GetIfTable2(&mut table) }.ok().ok()?;
    let table = NonNull::new(table)?;
    // SAFETY: the rows follow the count, and nothing of them is used after they are freed.
    unsafe {
        let count = (*table.as_ptr()).NumEntries as usize;
        let rows = std::slice::from_raw_parts((&raw const (*table.as_ptr()).Table).cast(), count);
        let sum = rows
            .iter()
            .filter(
                |row: &&windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2| {
                    row.InterfaceAndOperStatusFlags._bitfield & IS_CARD != 0
                },
            )
            .fold((0u64, 0u64), |sum, row| {
                (
                    sum.0.saturating_add(row.InOctets),
                    sum.1.saturating_add(row.OutOctets),
                )
            });
        FreeMibTable(table.as_ptr().cast());
        Some(sum)
    }
}

fn numbers() -> Vec<u32> {
    let mut numbers = vec![0u32; 1024];
    loop {
        let size = size_of_val(numbers.as_slice()) as u32;
        let mut used = 0;
        // SAFETY: the buffer is as long as said.
        if unsafe { EnumProcesses(numbers.as_mut_ptr(), size, &mut used) }.is_err() {
            return Vec::new();
        }
        // If it is full, there may be more.
        if used < size {
            numbers.truncate(used as usize / size_of::<u32>());
            return numbers;
        }
        numbers.resize(numbers.len() * 2, 0);
    }
}

/// `None` for a program that Windows says nothing about, such as a service of its own.
fn process(number: u32) -> Option<Process> {
    let process = ports::Process::new(number, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let name = process.name()?;
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: it is open, and all of these live as long as the calls. The table knows its length.
    unsafe {
        GetProcessTimes(process.0, &mut start, &mut end, &mut kernel, &mut user).ok()?;
        let length = size_of_val(&memory) as u32;
        GetProcessMemoryInfo(process.0, (&raw mut memory).cast(), length).ok()?;
    }
    Some(Process {
        number,
        name,
        busy: Duration::from_nanos((steps(kernel) + steps(user)).saturating_mul(100)),
        memory: memory.PrivateUsage as u64,
    })
}
