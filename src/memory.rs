//! Stops the program when it has too much memory, as macOS can't limit it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Reading a document of a thousand pages takes less than a tenth of this.
const MAX_BYTES: usize = 1024 * 1024 * 1024;

const OVER_A_LIMIT: i32 = 5;

struct Limited;

static IN_USE: AtomicUsize = AtomicUsize::new(0);

/// Ending the program can take a little memory, which mustn't end it again.
static IS_ENDING: AtomicBool = AtomicBool::new(false);

#[global_allocator]
static ALLOCATOR: Limited = Limited;

fn take(bytes: usize) {
    let in_use = IN_USE
        .fetch_add(bytes, Ordering::Relaxed)
        .saturating_add(bytes);
    if in_use > MAX_BYTES && !IS_ENDING.swap(true, Ordering::Relaxed) {
        std::process::exit(OVER_A_LIMIT);
    }
}

fn give_back(bytes: usize) {
    IN_USE.fetch_sub(bytes, Ordering::Relaxed);
}

// SAFETY: each function hands its arguments to the system's allocator as they
// are and returns what that returns, so it keeps `GlobalAlloc`'s promises if
// that does. Counting allocates nothing.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        take(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        take(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        give_back(layout.size());
        unsafe { System.dealloc(block, layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // Both are there while it's copied
        take(size);
        let moved = unsafe { System.realloc(block, layout, size) };
        if !moved.is_null() {
            give_back(layout.size());
        }
        moved
    }
}
