//! The clipboard as an IFF stream. iffparse.library reads and writes
//! clipboard.device through a `ClipboardHandle`, for which `amiga-sys` has
//! only the `unsafe` vectors: this module is the guard they lack.

use amiga_sys::Iffparse;
use amiga_sys::iffparse::Handle;
use amiga_sys::types as t;
use core::ptr::NonNull;

/// The primary clipboard unit, open; closed when dropped.
pub struct Clipboard<'a> {
    iffparse: &'a Iffparse,
    handle: NonNull<t::ClipboardHandle>,
}

impl<'a> Clipboard<'a> {
    /// Opens the clipboard. `None` when clipboard.device cannot be opened,
    /// and before iffparse.library 39, whose `OpenClipboard` damages the
    /// task when that happens.
    pub fn open(iffparse: &'a Iffparse) -> Option<Clipboard<'a>> {
        if iffparse.version() < 39 {
            return None;
        }
        // L1 gap: no safe `OpenClipboard` with a guard.
        // SAFETY: the library is version 39 or later. The handle is closed
        // by `drop`, in this task, and the IFF handles that use it borrow
        // this value, so they are gone by then.
        let handle = unsafe { iffparse.OpenClipboard(t::PRIMARY_CLIP as i32) }?;
        Some(Clipboard { iffparse, handle })
    }

    /// An IFF handle that reads or writes this clipboard, not yet open. It
    /// borrows the clipboard exclusively: one stream at a time, and none
    /// after the clipboard is closed.
    pub fn stream(&mut self) -> Option<Handle<'_>> {
        let iff = self.iffparse.AllocIFF()?.into_raw();
        // L1 gap: no safe `InitIFFasClip`; the safe handle cannot be given a clipboard.
        // SAFETY: the handle is new from `AllocIFF`, not open, and owned by
        // nothing since `into_raw`. Its stream is set to this clipboard
        // handle, which stays open while the result borrows `self`, and
        // nothing else does I/O on it meanwhile. The guard made from it
        // owns it again and frees it.
        unsafe {
            (*iff.as_ptr()).iff_Stream = self.handle.as_ptr() as u32;
            self.iffparse.InitIFFasClip(iff.as_ptr());
            Some(Handle::from_raw(self.iffparse, iff))
        }
    }
}

impl Drop for Clipboard<'_> {
    fn drop(&mut self) {
        // L1 gap: no safe `CloseClipboard`.
        // SAFETY: `OpenClipboard` returned the handle to this task, every
        // IFF handle that used it borrowed this value and is gone, and it
        // is not used again.
        unsafe { self.iffparse.CloseClipboard(self.handle.as_ptr()) };
    }
}
