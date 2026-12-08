//! Rust-native AmigaOS memory selection.
//!
//! ```rust,no_run
//! #![feature(allocator_ext)]
//! use amiga_core::mem::Memory;
//! let mut plane = Vec::with_capacity_in(1024, Memory::CHIP);
//! plane.push(0u8);
//! ```
//!
//! Every block is tracked and released at process exit, including after a panic.

use std::alloc::{AllocError, Allocator, Layout};
use std::os::amigaos::memory as os;
use std::ptr::NonNull;
use amiga_sys::exec;
use amiga_sys::types as t;

/// An allocator for a specific kind of AmigaOS memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    requirements: u32,
}

impl Memory {
    /// Any memory, preferring Fast RAM.
    pub const ANY: Self = Self::from_flags(os::MEMF_ANY);
    /// Chip RAM, required for data used by the custom chips.
    pub const CHIP: Self = Self::from_flags(os::MEMF_CHIP);
    /// Fast RAM. Allocation fails on machines that have none.
    pub const FAST: Self = Self::from_flags(os::MEMF_FAST);
    /// Memory that may be shared with other tasks and interrupts.
    pub const PUBLIC: Self = Self::from_flags(os::MEMF_PUBLIC);

    /// Uses raw `MEMF_*` requirement flags.
    pub const fn from_flags(requirements: u32) -> Self {
        Self { requirements }
    }

    /// Requests zeroed memory for every allocation.
    pub const fn cleared(self) -> Self {
        Self::from_flags(self.requirements | os::MEMF_CLEAR)
    }

    /// Also requires memory that is safe to share.
    pub const fn public(self) -> Self {
        Self::from_flags(self.requirements | os::MEMF_PUBLIC)
    }

    /// Returns the raw `MEMF_*` requirement flags.
    pub const fn flags(self) -> u32 {
        self.requirements
    }

    /// Returns currently free bytes satisfying these memory requirements.
    ///
    /// This is a snapshot; other tasks may allocate memory immediately afterward.
    pub fn available_bytes(self) -> usize {
        // SAFETY: exec_base returns a valid system library base and flags are NDK memory requirements.
        unsafe { exec::AvailMem(amiga_sys::exec_base(), self.requirements) as usize }
    }

    /// Returns size of largest currently free block satisfying these requirements.
    ///
    /// This scan is slower than [`available_bytes`](Self::available_bytes).
    pub fn largest_available_block(self) -> usize {
        // SAFETY: exec_base returns a valid system library base and flags are NDK memory requirements.
        unsafe { exec::AvailMem(amiga_sys::exec_base(), self.requirements | t::MEMF_LARGEST) as usize }
    }

    fn allocate_with(self, layout: Layout, requirements: u32) -> Result<NonNull<[u8]>, AllocError> {
        // SAFETY: the block is released only through `Allocator::deallocate`.
        let pointer = unsafe { os::allocate(layout, requirements) };
        NonNull::new(pointer)
            .map(|pointer| NonNull::slice_from_raw_parts(pointer, layout.size()))
            .ok_or(AllocError)
    }
}

// SAFETY: all `Memory` values share one tracked allocator, so a block from any
// copy may be released through another, and blocks stay valid until released.
unsafe impl Allocator for Memory {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        self.allocate_with(layout, self.requirements)
    }

    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        self.allocate_with(layout, self.requirements | os::MEMF_CLEAR)
    }

    unsafe fn deallocate(&self, pointer: NonNull<u8>, layout: Layout) {
        // SAFETY: the caller passes a live block from this allocator.
        unsafe { os::deallocate(pointer.as_ptr(), layout) };
    }
}
