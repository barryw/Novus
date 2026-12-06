//! Exec allocator. AmigaOS does not reclaim task memory at exit, so heap
//! chunks and every separate block are released even when a program
//! panics.

use crate::alloc::Layout;
use crate::ptr::{self, null_mut};
use crate::sys::pal::syscall::{self as sys, addr};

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
        while !CHUNKS.is_null() {
            let next = CHUNKS.cast::<*mut u8>().read();
            sys::free_mem(addr(CHUNKS), CHUNK_SIZE as u32);
            CHUNKS = next;
        }
    }
}

// Small blocks. `AllocMem` walks the system free list, which takes seconds once
// a program holds thousands of small objects, so sizes up to `SMALL_MAX` are
// carved from 32 KiB chunks and recycled through one free list per 8-byte
// size class. A freed block's first word links it into its list.
//
// ponytail: chunks go back to exec only at exit, and a freed block serves only
// its own size class. Add coalescing if programs show this wasting memory.
const MEMF_PUBLIC: u32 = 1 << 0;
const MEMF_CLEAR: u32 = 1 << 16;
const SMALL_MAX: usize = 512;
const CHUNK_SIZE: usize = 32 * 1024;

static mut FREE: [*mut u8; SMALL_MAX / 8] = [null_mut(); SMALL_MAX / 8];
static mut CHUNKS: *mut u8 = null_mut();
static mut BUMP: *mut u8 = null_mut();
static mut BUMP_LEFT: usize = 0;

/// Size class for layouts served from chunks; larger or over-aligned layouts
/// are separate `AllocMem` blocks.
#[inline]
fn class(layout: Layout) -> Option<usize> {
    (layout.size() <= SMALL_MAX && layout.align() <= EXEC_ALIGNMENT)
        .then(|| (layout.size().max(1) + 7) / 8 - 1)
}

#[inline]
unsafe fn free_list(class: usize) -> *mut *mut u8 {
    // SAFETY: `class` is below the array length.
    unsafe { (&raw mut FREE).cast::<*mut u8>().add(class) }
}

unsafe fn alloc_small(class: usize) -> *mut u8 {
    let size = (class + 1) * 8;
    // SAFETY: the lists and the bump pointer are only touched under Forbid.
    unsafe {
        sys::forbid();
        let list = free_list(class);
        let head = list.read();
        if !head.is_null() {
            list.write(head.cast::<*mut u8>().read());
            sys::permit();
            return head;
        }
        let mut created = false;
        if BUMP_LEFT < size {
            // The unused tail of the old chunk, under `SMALL_MAX` bytes, is dropped.
            let raw = sys::alloc_mem(CHUNK_SIZE as u32, MEMF_PUBLIC);
            let raw = ptr::with_exposed_provenance_mut::<u8>(raw as usize);
            if raw.is_null() {
                sys::permit();
                return null_mut();
            }
            // The first 8 bytes link the chunk for `release_all`.
            raw.cast::<*mut u8>().write(CHUNKS);
            CHUNKS = raw;
            BUMP = raw.add(EXEC_ALIGNMENT);
            BUMP_LEFT = CHUNK_SIZE - EXEC_ALIGNMENT;
            created = true;
        }
        let pointer = BUMP;
        BUMP = BUMP.add(size);
        BUMP_LEFT -= size;
        sys::permit();
        if created {
            crate::sys::pal::register_exit_handler();
        }
        pointer
    }
}

#[inline]
pub unsafe fn alloc(layout: Layout) -> *mut u8 {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::alloc`.
    unsafe {
        match class(layout) {
            Some(class) => alloc_small(class),
            None => allocate(layout, MEMF_PUBLIC),
        }
    }
}

#[inline]
pub unsafe fn alloc_zeroed(layout: Layout) -> *mut u8 {
    // SAFETY: preconditions are forwarded from `GlobalAlloc::alloc_zeroed`.
    unsafe {
        let Some(class) = class(layout) else {
            return allocate(layout, MEMF_PUBLIC | MEMF_CLEAR);
        };
        let pointer = alloc_small(class);
        if !pointer.is_null() {
            pointer.write_bytes(0, layout.size());
        }
        pointer
    }
}

#[inline]
pub unsafe fn dealloc(pointer: *mut u8, layout: Layout) {
    // SAFETY: `pointer` came from `alloc` with this layout, so the class matches.
    unsafe {
        let Some(class) = class(layout) else {
            return deallocate(pointer);
        };
        sys::forbid();
        let list = free_list(class);
        pointer.cast::<*mut u8>().write(list.read());
        list.write(pointer);
        sys::permit();
    }
}

#[inline]
pub unsafe fn realloc(pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    // SAFETY: `layout.align()` is valid, and `new_size` was checked by the caller.
    let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
    if class(layout).is_some() && class(layout) == class(new_layout) {
        return pointer;
    }
    // SAFETY: preconditions are forwarded from `GlobalAlloc::realloc`.
    unsafe { super::realloc_fallback(pointer, layout, new_size) }
}
