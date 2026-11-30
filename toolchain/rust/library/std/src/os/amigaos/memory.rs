//! Tracked exec memory with explicit AllocMem requirements.
//!
//! Blocks are released automatically at process exit, including after a panic.

use crate::alloc::Layout;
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
