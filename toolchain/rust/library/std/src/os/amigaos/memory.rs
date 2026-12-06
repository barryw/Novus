//! Tracked exec memory with explicit AllocMem requirements.
//!
//! Blocks are released automatically at process exit, including after a panic.

use crate::alloc::{AllocError, Allocator, Layout};
use crate::ptr::NonNull;
use crate::sys::alloc::amigaos;

/// Any available memory.
pub const MEMF_ANY: u32 = 0;
/// Memory that is safe to share with other tasks and interrupts.
pub const MEMF_PUBLIC: u32 = 1 << 0;
/// Chip RAM, which custom chips can reach through DMA.
pub const MEMF_CHIP: u32 = 1 << 1;
/// Fast RAM, which custom chips cannot reach.
pub const MEMF_FAST: u32 = 1 << 2;
/// Memory that survives a soft reset.
pub const MEMF_LOCAL: u32 = 1 << 8;
/// Memory reachable through 24-bit DMA.
pub const MEMF_24BITDMA: u32 = 1 << 9;
/// Zero the allocation.
pub const MEMF_CLEAR: u32 = 1 << 16;

/// Allocates memory that satisfies `layout` and AllocMem `requirements`.
///
/// Returns null on failure.
///
/// # Safety
///
/// The returned block must be released only with [`deallocate`].
pub unsafe fn allocate(layout: Layout, requirements: u32) -> *mut u8 {
    // SAFETY: preconditions are forwarded to the tracked allocator.
    unsafe { amigaos::allocate(layout, requirements) }
}

/// Releases a block returned by [`allocate`].
///
/// # Safety
///
/// `pointer` must be live and must have been allocated with `layout`.
pub unsafe fn deallocate(pointer: *mut u8, _layout: Layout) {
    // SAFETY: preconditions are forwarded to the tracked allocator.
    unsafe { amigaos::deallocate(pointer) }
}

macro_rules! exec_allocators {
    ($($(#[$doc:meta])* $name:ident = $requirements:expr;)*) => {$(
        $(#[$doc])*
        ///
        /// The kind of memory is part of the collection's type, so a function
        /// can demand it: `fn show(image: &Vec<u16, Chip>)` rejects a plain
        /// `Vec<u16>` at compile time. Each allocation is one `AllocMem`
        /// call, which suits buffers rather than many small objects.
        #[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
        pub struct $name;

        unsafe impl Allocator for $name {
            fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
                if layout.size() == 0 {
                    return Ok(NonNull::slice_from_raw_parts(layout.dangling_ptr(), 0));
                }
                // SAFETY: the size is not zero.
                let pointer = unsafe { allocate(layout, $requirements) };
                NonNull::new(pointer)
                    .map(|pointer| NonNull::slice_from_raw_parts(pointer, layout.size()))
                    .ok_or(AllocError)
            }

            unsafe fn deallocate(&self, pointer: NonNull<u8>, layout: Layout) {
                if layout.size() != 0 {
                    // SAFETY: `pointer` came from `allocate` above with this layout.
                    unsafe { deallocate(pointer.as_ptr(), layout) }
                }
            }
        }
    )*};
}

exec_allocators! {
    /// Allocator for chip RAM, which the custom chips reach through DMA:
    /// `Vec::new_in(Chip)`.
    Chip = MEMF_CHIP;
    /// Allocator for fast RAM: `Vec::new_in(Fast)`. Allocation fails on a
    /// machine without fast RAM.
    Fast = MEMF_FAST;
    /// Allocator for memory shared with other tasks and interrupts:
    /// `Box::new_in(value, Public)`.
    Public = MEMF_PUBLIC;
}
