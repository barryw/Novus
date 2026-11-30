//! Tracked exec allocator. AmigaOS does not reclaim task memory at exit, so
//! every block is recorded and released even when a program panics.

use crate::alloc::Layout;
use crate::ptr::{self, null_mut};
use crate::sys::pal::syscall::{self as sys, addr};

const MEMF_ANY: u32 = 0;
const MEMF_CLEAR: u32 = 1 << 16;
const EXEC_ALIGNMENT: usize = 8;
const HEADER: usize = size_of::<Block>();

#[repr(C, align(8))]
struct Block {
    previous: *mut Block,
    next: *mut Block,
    raw: *mut u8,
    size: u32,
}

static mut BLOCKS: *mut Block = null_mut();

/// Allocates with AllocMem requirement flags such as `MEMF_CHIP`.
pub(crate) unsafe fn allocate(layout: Layout, requirements: u32) -> *mut u8 {
    let alignment = layout.align().max(EXEC_ALIGNMENT);
    let Some(overhead) = HEADER.checked_add(alignment - EXEC_ALIGNMENT) else {
        return null_mut();
    };
    let Some(total) = layout.size().checked_add(overhead) else {
        return null_mut();
    };

    // SAFETY: the block is large enough for the header, padding, and payload.
    unsafe {
        let raw = sys::alloc_mem(total as u32, requirements);
        let raw = ptr::with_exposed_provenance_mut::<u8>(raw as usize);
        if raw.is_null() {
            return null_mut();
        }
        crate::sys::pal::register_exit_handler();

        let user = raw.add(overhead).map_addr(|address| address & !(alignment - 1));
        let block = user.cast::<Block>().sub(1);
        sys::forbid();
        block.write(Block { previous: null_mut(), next: BLOCKS, raw, size: total as u32 });
        if !BLOCKS.is_null() {
            (*BLOCKS).previous = block;
        }
        BLOCKS = block;
        sys::permit();
        user
    }
}

/// Releases a pointer returned by [`allocate`].
pub(crate) unsafe fn deallocate(pointer: *mut u8) {
    // SAFETY: the caller passes a live allocation, which has a header before it.
    unsafe {
        let block = pointer.cast::<Block>().sub(1);
        sys::forbid();
        let Block { previous, next, raw, size } = block.read();
        if previous.is_null() {
            BLOCKS = next;
        } else {
            (*previous).next = next;
        }
        if !next.is_null() {
            (*next).previous = previous;
        }
        sys::permit();
        sys::free_mem(addr(raw), size);
    }
}

/// Frees everything still allocated. Called once during process exit.
pub(crate) unsafe fn release_all() {
    // SAFETY: no Rust code runs after this except the startup object.
    unsafe {
        while !BLOCKS.is_null() {
            let Block { next, raw, size, .. } = BLOCKS.read();
            BLOCKS = next;
            sys::free_mem(addr(raw), size);
        }
    }
}

#[inline]
pub unsafe fn alloc(layout: Layout) -> *mut u8 {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::alloc`.
    unsafe { allocate(layout, MEMF_ANY) }
}

#[inline]
pub unsafe fn alloc_zeroed(layout: Layout) -> *mut u8 {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::alloc_zeroed`.
    unsafe { allocate(layout, MEMF_ANY | MEMF_CLEAR) }
}

#[inline]
pub unsafe fn dealloc(pointer: *mut u8, _layout: Layout) {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::dealloc`.
    unsafe { deallocate(pointer) }
}

#[inline]
pub unsafe fn realloc(pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::realloc`.
    unsafe { super::realloc_fallback(pointer, layout, new_size) }
}
