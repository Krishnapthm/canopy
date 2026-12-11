//! Large Rust buffers go straight to the VM so freeing them returns their pages.
//! On macOS, malloc can retain freed multi-megabyte buffers from PDF rasterization,
//! browser snapshots and screenshots in its large allocation cache.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr,
};

struct Allocator;

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

fn mapped(layout: Layout) -> bool {
    // Anonymous mappings are page aligned. Keep over-aligned allocations with System.
    layout.size() >= 1024 * 1024
        && usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })
            .is_ok_and(|page_size| layout.align() <= page_size)
}

// SAFETY: allocation and deallocation select the same backend from the layout.
// Anonymous mappings are private, writable, page aligned and initially zeroed.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !mapped(layout) {
            return unsafe { System.alloc(layout) };
        }
        let address = unsafe {
            libc::mmap(
                ptr::null_mut(),
                layout.size(),
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if address == libc::MAP_FAILED { ptr::null_mut() } else { address.cast() }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if mapped(layout) {
            unsafe { self.alloc(layout) }
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    unsafe fn dealloc(&self, address: *mut u8, layout: Layout) {
        if mapped(layout) {
            unsafe { libc::munmap(address.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(address, layout) };
        }
    }

    unsafe fn realloc(&self, address: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // GlobalAlloc requires the new size to form a valid layout at the old alignment.
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        if !mapped(layout) && !mapped(new_layout) {
            return unsafe { System.realloc(address, layout, new_size) };
        }
        let new_address = unsafe { self.alloc(new_layout) };
        if !new_address.is_null() {
            unsafe {
                ptr::copy_nonoverlapping(address, new_address, layout.size().min(new_size));
                self.dealloc(address, layout);
            }
        }
        new_address
    }
}
