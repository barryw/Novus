//! Data for the custom chips, in chip RAM.
//!
//! The blitter, Copper, sprites, bitplanes, and audio DMA read only chip RAM.
//! A [`Chip`] value exists only in a static declared with [`chip!`]: the
//! linker gathers those statics into a hunk that LoadSeg puts in chip RAM, so
//! an API that takes `&Chip<T>` needs no copy and no check.
//!
//! [`chip!`]: crate::chip!

use core::cell::UnsafeCell;

/// A `T` in chip RAM, aligned to 8 bytes for AGA's widest fetch mode.
///
/// Declare one with [`chip!`](crate::chip!). The operating system may write
/// to it while hardware uses it (sprite position words, for example), so Rust
/// code reads it only through the methods of the types that hold it.
#[repr(C, align(8))]
pub struct Chip<T: ?Sized> {
    value: UnsafeCell<T>,
}

// SAFETY: Rust code never creates a mutable reference to the contents; the
// only writers are the operating system and the custom chips.
unsafe impl<T: ?Sized + Sync> Sync for Chip<T> {}

impl<T> Chip<T> {
    /// Wraps `value` for a static in the chip section.
    ///
    /// # Safety
    ///
    /// The result must be the initializer of a static in the `.chip` link
    /// section, as [`chip!`](crate::chip!) declares it.
    #[doc(hidden)]
    pub const unsafe fn __new(value: T) -> Self {
        Self { value: UnsafeCell::new(value) }
    }
}

impl<T: ?Sized> Chip<T> {
    /// Returns the address the custom chips read.
    pub const fn as_ptr(&self) -> *mut T {
        self.value.get()
    }

    /// Whether Exec reports this data in chip RAM. Always true for data
    /// declared with [`chip!`](crate::chip!) in a program loaded by LoadSeg.
    #[cfg(target_arch = "m68k")]
    pub fn in_chip_ram(&self) -> bool {
        // SAFETY: TypeOfMem only looks the address up in Exec's memory list.
        let attributes = unsafe { amiga_sys::exec::TypeOfMem(amiga_sys::exec_base(), self.as_ptr().cast()) };
        attributes & amiga_sys::types::MEMF_CHIP != 0
    }
}

/// Declares statics in chip RAM, for data the custom chips read.
///
/// Each static has type [`Chip<T>`](crate::Chip) for the declared `T`. The
/// value must not hold addresses: the linker rejects a pointer or reference
/// in chip data.
///
/// ```ignore
/// amiga::chip! {
///     /// One cycle of a square wave for audio DMA.
///     static SQUARE: [i8; 4] = [127, 127, -128, -128];
/// }
/// ```
#[macro_export]
#[cfg_attr(target_arch = "m68k", allow_internal_unsafe)]
macro_rules! chip {
    ($($(#[$attr:meta])* $vis:vis static $name:ident: $ty:ty = $value:expr;)*) => {$(
        $(#[$attr])*
        #[cfg_attr(target_arch = "m68k", unsafe(link_section = ".chip"))]
        $vis static $name: $crate::Chip<$ty> = {
            // Outside the unsafe block, so the value cannot use unsafe code.
            let value: $ty = $value;
            // SAFETY: the static is in the chip section, which LoadSeg loads
            // into chip RAM.
            unsafe { $crate::Chip::__new(value) }
        };
    )*};
}
