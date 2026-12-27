//! Gives big blocks of memory back to the system as soon as they are free.
//!
//! macOS and Linux keep freed blocks for reuse, so after one picture of a whole display the
//! process in the menu bar would keep using 28 MB for nothing. Pictures get a mapping of their own instead.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr,
};

pub struct Allocator;

const BIG: usize = 1024 * 1024;
/// Mappings start at a page, and a page has at least this many bytes.
const PAGE: usize = 4096;

fn has_own_mapping(layout: Layout) -> bool {
    layout.size() >= BIG && layout.align() <= PAGE
}

// SAFETY: `alloc` and `dealloc` get the same layout for a block, so they always agree on where
// it came from. `realloc` keeps its default, which allocates, copies and frees.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !has_own_mapping(layout) {
            return unsafe { System.alloc(layout) };
        }
        let block = unsafe {
            libc::mmap(
                ptr::null_mut(),
                layout.size(),
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if block == libc::MAP_FAILED {
            ptr::null_mut()
        } else {
            block.cast()
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if has_own_mapping(layout) {
            // A new mapping is always zero.
            unsafe { self.alloc(layout) }
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if has_own_mapping(layout) {
            unsafe { libc::munmap(block.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(block, layout) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_of_every_size_hold_their_bytes_while_growing() {
        let mut bytes: Vec<u8> = Vec::new();
        let mut step = 1;
        while bytes.len() < 3 * BIG {
            let start = bytes.len();
            bytes.extend((start..start + step).map(|n| n as u8));
            step *= 2;
        }
        assert!(bytes.iter().enumerate().all(|(n, byte)| *byte == n as u8));
        bytes.truncate(BIG - 1);
        bytes.shrink_to_fit();
        assert!(bytes.iter().enumerate().all(|(n, byte)| *byte == n as u8));
        assert!(vec![0u8; 2 * BIG].iter().all(|byte| *byte == 0));
    }
}
