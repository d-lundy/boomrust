//! Which programs wait for others on which port, and how to end one.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, HANDLE},
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
            TCP_TABLE_OWNER_PID_LISTENER,
        },
        System::Threading::{
            OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
            TerminateProcess,
        },
    },
    core::PWSTR,
};

use crate::core::ports::{self, Open};

const VERSION_4: u32 = 2;
const VERSION_6: u32 = 23;

pub fn list() -> Result<Vec<Open>, String> {
    let mut all = Vec::new();
    for row in table::<MIB_TCPROW_OWNER_PID>(VERSION_4)? {
        let address = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
        all.push(open(row.dwLocalPort, address.into(), row.dwOwningPid));
    }
    // Missing where the long addresses are turned off.
    for row in table::<MIB_TCP6ROW_OWNER_PID>(VERSION_6).unwrap_or_default() {
        let address = Ipv6Addr::from(row.ucLocalAddr);
        all.push(open(row.dwLocalPort, address.into(), row.dwOwningPid));
    }
    Ok(ports::sorted(all))
}

fn open(port: u32, address: IpAddr, process: u32) -> Open {
    Open {
        // Only the lower half counts, with the higher byte first.
        port: u16::from_be(port as u16),
        process: name(process).map(|name| (process, name)),
        is_public: ports::is_public(address),
    }
}

/// `Row` has to be the one that belongs to this version.
fn table<Row: Copy>(version: u32) -> Result<Vec<Row>, String> {
    let mut size = 0;
    let mut data: Vec<u32> = Vec::new();
    // It can grow in between.
    for _ in 0..5 {
        let to = (!data.is_empty()).then_some(data.as_mut_ptr().cast());
        // SAFETY: the buffer is at least as long as `size` says.
        let result = unsafe {
            GetExtendedTcpTable(
                to,
                &mut size,
                false,
                version,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match result {
            0 if !data.is_empty() => {
                let room = (size_of_val(data.as_slice()) - size_of::<u32>()) / size_of::<Row>();
                let count = (data[0] as usize).min(room);
                // SAFETY: the rows follow the count. They consist of numbers, and need no more than its
                // alignment.
                let rows =
                    unsafe { std::slice::from_raw_parts(data.as_ptr().add(1).cast(), count) };
                return Ok(rows.to_vec());
            }
            result if result == 0 || result == ERROR_INSUFFICIENT_BUFFER.0 => {
                data = vec![0; size as usize / size_of::<u32>() + 64];
                size = size_of_val(data.as_slice()) as u32;
            }
            _ => break,
        }
    }
    Err("Windows did not say which ports are open.".into())
}

/// Closes itself.
pub struct Process(pub HANDLE);

impl Process {
    pub fn new(number: u32, rights: PROCESS_ACCESS_RIGHTS) -> windows::core::Result<Self> {
        // SAFETY: a plain call.
        unsafe { OpenProcess(rights, false, number) }.map(Self)
    }

    pub fn name(&self) -> Option<String> {
        let mut path = [0; 1024];
        let mut length = path.len() as u32;
        // SAFETY: the buffer is as long as said.
        unsafe {
            let to = PWSTR(path.as_mut_ptr());
            QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, to, &mut length).ok()?;
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        let name = path.rsplit('\\').next().unwrap_or_default();
        Some(name.strip_suffix(".exe").unwrap_or(name).into())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: it is open, and nobody else closes it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn name(process: u32) -> Option<String> {
    Process::new(process, PROCESS_QUERY_LIMITED_INFORMATION)
        .ok()?
        .name()
}

/// Windows has no way to ask any program to end, so this one always ends at once.
pub fn end(open: &Open, _: bool) -> Result<(), String> {
    const GONE: &str = "It no longer has this port.";
    let (number, _) = open.process.as_ref().ok_or(GONE)?;
    let reason = |error: windows::core::Error| error.message();
    // While this is open, its number can't belong to another program.
    let process = Process::new(*number, PROCESS_TERMINATE).map_err(reason)?;
    if !list()?.contains(open) {
        return Err(GONE.into());
    }
    // SAFETY: it is open, with the right to do this.
    unsafe { TerminateProcess(process.0, 1) }.map_err(reason)
}

/// The same for a program that `look` has found with this number and name.
pub fn end_named(number: u32, name: &str, _: bool) -> Result<(), String> {
    let reason = |error: windows::core::Error| error.message();
    let process = match Process::new(
        number,
        PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
    ) {
        Ok(process) => process,
        // Nobody has this number any more.
        Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Ok(()),
        Err(error) => return Err(reason(error)),
    };
    // Another program can have it by now.
    if process.name().as_deref() != Some(name) {
        return Ok(());
    }
    // SAFETY: it is open, with the right to do this.
    unsafe { TerminateProcess(process.0, 1) }.map_err(reason)
}
