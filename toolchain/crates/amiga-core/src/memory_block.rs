//! Owned Exec memory for compact programs that need an explicit memory class.

use amiga_sys::{exec, exit::Tracked, types as t};
use core::{ops::{Deref, DerefMut}, ptr::NonNull};

/// Exec memory class requested for a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryClass {
    /// Memory accessible to custom chips.
    Chip,
    /// Fast memory, never Chip memory.
    Fast,
}

struct Block {
    ptr: NonNull<u8>,
    bytes: u32,
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: this block was allocated by Exec and has not been freed.
        unsafe { exec::FreeMem(amiga_sys::exec_base(), self.ptr.as_ptr().cast(), self.bytes) };
    }
}

/// Mutable, eight-byte-aligned Exec block, freed on drop or process exit.
pub struct MemoryBlock {
    held: Tracked<Block>,
}

/// Bounded volatile 32-bit view of an owned, aligned Exec memory block.
pub struct VolatileWords<'a> {
    block: &'a mut MemoryBlock,
}

impl VolatileWords<'_> {
    /// Number of 32-bit words in the block.
    pub fn len(&self) -> usize { self.block.held.bytes as usize / 4 }

    /// Read one word without allowing the compiler to remove the memory access.
    #[inline(always)]
    pub fn read(&self, index: usize) -> Option<u32> {
        if index >= self.len() { return None; }
        // SAFETY: MemoryBlock is eight-byte aligned and index lies within it.
        Some(unsafe { self.block.held.ptr.as_ptr().cast::<u32>().add(index).read_volatile() })
    }

    /// Write one word without allowing the compiler to remove the memory access.
    #[inline(always)]
    pub fn write(&mut self, index: usize, value: u32) -> bool {
        if index >= self.len() { return false; }
        // SAFETY: MemoryBlock is eight-byte aligned and index lies within it.
        unsafe { self.block.held.ptr.as_ptr().cast::<u32>().add(index).write_volatile(value) };
        true
    }

    /// Visit every word in address order without a per-access bounds result.
    #[inline(always)]
    pub fn for_each_read(&self, mut visit: impl FnMut(usize, u32)) {
        let base = self.block.held.ptr.as_ptr().cast::<u32>();
        for index in 0..self.len() {
            // SAFETY: index is within this aligned block's word count.
            visit(index, unsafe { base.add(index).read_volatile() });
        }
    }

    /// Write every word in address order using values supplied by `value`.
    #[inline(always)]
    pub fn for_each_write(&mut self, mut value: impl FnMut(usize) -> u32) {
        let base = self.block.held.ptr.as_ptr().cast::<u32>();
        for index in 0..self.len() {
            // SAFETY: index is within this aligned block's word count.
            unsafe { base.add(index).write_volatile(value(index)) };
        }
    }
}

impl MemoryBlock {
    /// Allocates `bytes` zeroed bytes in Chip or Fast memory. Returns `None` on invalid
    /// size or allocation failure.
    pub fn new(bytes: usize, class: MemoryClass) -> Option<Self> {
        let bytes = u32::try_from(bytes).ok().filter(|&bytes| bytes != 0 && bytes <= isize::MAX as u32)?;
        let flags = match class {
            MemoryClass::Chip => t::MEMF_CHIP,
            MemoryClass::Fast => t::MEMF_FAST,
        };
        // SAFETY: Exec returns at least eight-byte-aligned memory of this size.
        let ptr = NonNull::new(unsafe { exec::AllocMem(amiga_sys::exec_base(), bytes, flags | t::MEMF_CLEAR) }.cast())?;
        let held = Tracked::new(Block { ptr, bytes }).ok()?;
        Some(Self { held })
    }

    /// Borrow this block as bounded native-endian volatile 32-bit words.
    pub fn volatile_words(&mut self) -> Option<VolatileWords<'_>> {
        (self.held.bytes % 4 == 0).then_some(VolatileWords { block: self })
    }
}

impl Deref for MemoryBlock {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        // SAFETY: owner holds `bytes` readable bytes until drop.
        unsafe { core::slice::from_raw_parts(self.held.ptr.as_ptr(), self.held.bytes as usize) }
    }
}

impl DerefMut for MemoryBlock {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: exclusive owner holds `bytes` writable bytes until drop.
        unsafe { core::slice::from_raw_parts_mut(self.held.ptr.as_ptr(), self.held.bytes as usize) }
    }
}
