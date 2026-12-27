//! Memory that the display server can read and write too.

use std::{
    io,
    os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
    ptr::NonNull,
};

pub struct Shared {
    file: OwnedFd,
    start: NonNull<u32>,
    /// In pixels.
    length: usize,
}

impl Shared {
    pub fn new(pixels: usize) -> io::Result<Self> {
        let bytes = pixels * 4;
        // SAFETY: plain calls, and every result is checked. The file belongs to nobody else yet.
        unsafe {
            let file = libc::memfd_create(c"boomrust".as_ptr(), libc::MFD_CLOEXEC);
            if file < 0 {
                return Err(io::Error::last_os_error());
            }
            let file = OwnedFd::from_raw_fd(file);
            let size = libc::off_t::try_from(bytes).map_err(io::Error::other)?;
            if libc::ftruncate(file.as_raw_fd(), size) != 0 {
                return Err(io::Error::last_os_error());
            }
            let start = libc::mmap(
                std::ptr::null_mut(),
                bytes,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            );
            if start == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                file,
                start: NonNull::new(start.cast()).ok_or(io::ErrorKind::OutOfMemory)?,
                length: pixels,
            })
        }
    }

    pub fn file(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }

    /// The other side only touches the memory when it was asked to, and every caller waits until
    /// that is done.
    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the mapping is this long, starts at a page, and any bytes are valid numbers.
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.length) }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: mapped in `new` with this length, and nothing borrows it any more.
        unsafe { libc::munmap(self.start.as_ptr().cast(), self.length * 4) };
    }
}
