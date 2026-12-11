//! Per-opener library bases for `#[amiga_library(per_opener = State)]`.
//!
//! `OpenLibrary` returns a copy of the shared base, with the vectors before it
//! and the opener's state after it. `CloseLibrary` drops the state and frees
//! the copy; the shared base keeps the open count and delayed expunge.

use super::{LibraryContext, broken, catch};
use amiga_sys::{exec, exec_base, types as t};
use core::mem::{align_of, size_of};
use core::ptr::{self, null_mut};

/// One opener's library base.
#[repr(C)]
struct Opener<S> {
    context: LibraryContext,
    shared: *mut LibraryContext,
    state: S,
}

/// Library base that Exec passed to a vector in `A6`.
///
/// Only resident assembly creates one, so safe code cannot forge a base.
#[repr(transparent)]
pub struct LibraryHandle(*mut LibraryContext);

/// Makes a per-opener copy of the shared base and its default state.
///
/// Runs inside `OpenLibrary`, under `Forbid`, on the opener's task: `S::default`
/// must not wait. Returns a null handle, so the open fails, if memory is
/// short, if `S::default` panics, or once the library is broken.
pub fn open_opener<S: Default>(shared: LibraryHandle) -> LibraryHandle {
    const {
        assert!(size_of::<Opener<S>>() <= 0xFFFF, "per-opener state is larger than a library base can be");
        assert!(align_of::<Opener<S>>() <= 4, "per-opener state needs more than 4-byte alignment");
    }
    if broken() {
        return LibraryHandle(null_mut());
    }
    let shared = shared.0;
    let positive = size_of::<Opener<S>>() as u32;
    // SAFETY: Exec passes its live shared base. The copy holds the jump table
    // (lib_NegSize bytes before the base) and the base itself, and is freed
    // only by `close_opener`.
    unsafe {
        let negative = u32::from((*shared).header.lib_NegSize);
        let memory = exec::AllocMem(exec_base(), negative + positive, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<u8>();
        if memory.is_null() {
            return LibraryHandle(null_mut());
        }
        exec::CopyMem(exec_base(), shared.cast::<u8>().sub(negative as usize).cast(), memory.cast(),
                      negative + size_of::<LibraryContext>() as u32);
        // The copied jump table is code: the instruction cache must not hold
        // stale contents for this memory.
        exec::CacheClearU(exec_base());
        let opener = memory.add(negative as usize).cast::<Opener<S>>();
        (*opener).context.header.lib_PosSize = positive as u16;
        (*opener).context.header.lib_OpenCnt = 1;
        (*opener).shared = shared;
        // A panic in `S::default` writes no state, so only the memory goes.
        if catch(|| ptr::write(&raw mut (*opener).state, S::default())).is_none() {
            exec::FreeMem(exec_base(), memory.cast(), negative + positive);
            return LibraryHandle(null_mut());
        }
        LibraryHandle(opener.cast())
    }
}

/// Drops an opener's state and frees its base; returns the shared base.
/// A drop that panics leaves the rest of the state undropped; the base is
/// freed all the same.
pub fn close_opener<S>(base: LibraryHandle) -> LibraryHandle {
    let opener = base.0.cast::<Opener<S>>();
    // SAFETY: Exec passes a base that `open_opener` made and that is closed once.
    unsafe {
        let shared = (*opener).shared;
        catch(|| ptr::drop_in_place(&raw mut (*opener).state));
        let negative = usize::from((*opener).context.header.lib_NegSize);
        let size = negative + usize::from((*opener).context.header.lib_PosSize);
        exec::FreeMem(exec_base(), opener.cast::<u8>().sub(negative).cast(), size as u32);
        LibraryHandle(shared)
    }
}

/// Calls `call` with the state of the opener whose base Exec passed.
///
/// A per-opener base belongs to the task that opened it; callers that share
/// one base between tasks must serialize their calls.
pub fn with_opener<S, R>(base: LibraryHandle, call: impl FnOnce(&mut S) -> R) -> R {
    // SAFETY: the base came from `open_opener::<S>` and stays open during the call.
    call(unsafe { &mut (*base.0.cast::<Opener<S>>()).state })
}
