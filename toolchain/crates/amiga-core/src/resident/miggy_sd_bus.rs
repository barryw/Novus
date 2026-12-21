//! Shared Miggy1200 SD DMA register lock, compatible with the C NanoBus.

use amiga_sys::{exec, exec_base, types as t};
use core::{mem::{offset_of, size_of}, ptr};

const NAME: &[u8; 18] = b"NanoMig SD DMA v1\0";

#[repr(C)]
struct NanoBus {
    semaphore: t::SignalSemaphore,
    users: u32,
    name: [u8; 24],
}

const _: () = {
    assert!(size_of::<NanoBus>() == 74);
    assert!(offset_of!(NanoBus, users) == 46);
    assert!(offset_of!(NanoBus, name) == 50);
};

/// Failure to attach to the shared Miggy1200 SD register lock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MiggySdBusError {
    /// A legacy resident driver uses the register bank without this lock.
    LegacyDriver,
    /// Exec could not allocate the shared semaphore.
    NoMemory,
    /// The shared reference counter cannot accept another owner.
    Full,
    /// A semaphore with this name does not have the C NanoBus layout.
    IncompatibleOwner,
    /// A blocking lock was requested outside the unit worker task.
    WrongContext,
}

/// Reference to the C-compatible `NanoMig SD DMA v1` semaphore.
///
/// May be created during OpenDevice. Use `Request::with_sd_bus` from a unit
/// worker to enter the DMA register bank.
pub struct MiggySdBus(*mut NanoBus);

/// Lives on the worker stack outside the resident panic boundary.
#[derive(Default)]
pub(super) struct HeldSdBus(*mut NanoBus);

impl HeldSdBus {
    pub(super) fn with_lock<R>(&mut self, bus: &MiggySdBus, call: impl FnOnce() -> R)
        -> Result<R, MiggySdBusError>
    {
        debug_assert!(self.0.is_null());
        let base = exec_base();
        // SAFETY: this API runs only in a unit worker. Exec cannot wait
        // inside Forbid or Disable. The borrowed bus pins its semaphore.
        unsafe {
            if (*base).TDNestCnt >= 0 || (*base).IDNestCnt >= 0 {
                return Err(MiggySdBusError::WrongContext);
            }
            exec::ObtainSemaphore(base, &raw mut (*bus.0).semaphore);
        }
        self.0 = bus.0;
        let result = call();
        self.release();
        Ok(result)
    }

    fn release(&mut self) {
        let bus = core::mem::replace(&mut self.0, ptr::null_mut());
        if !bus.is_null() {
            // SAFETY: the worker releases its own obtain. On a resident
            // panic, the abandoned call has not dropped the borrowed owner.
            unsafe { exec::ReleaseSemaphore(exec_base(), &raw mut (*bus).semaphore) };
        }
    }
}

impl Drop for HeldSdBus {
    fn drop(&mut self) { self.release(); }
}

unsafe fn legacy_driver(base: *mut t::ExecBase) -> bool {
    // SAFETY: caller holds Forbid; Exec's DeviceList cannot change.
    unsafe {
        let mut node = (*base).DeviceList.lh_Head;
        while !(*node).ln_Succ.is_null() {
            let library = node.cast::<t::Library>();
            let id = (*library).lib_IdString.cast::<u8>();
            if !id.is_null() && ((*library).lib_Version == 0 || (*library).lib_Version == 48)
                && (*library).lib_Revision < 3 {
                let mut matched = true;
                for (index, expected) in b"NanoMig SD ".iter().enumerate() {
                    let actual = *id.add(index);
                    if actual != *expected { matched = false; break; }
                }
                if matched { return true; }
            }
            node = (*node).ln_Succ;
        }
        false
    }
}

unsafe fn release_reference(bus: *mut NanoBus) {
    // SAFETY: every owner owns one counted reference. C uses the same
    // Forbid-protected counter and removes the semaphore only at zero.
    unsafe {
        let base = exec_base();
        exec::Forbid(base);
        (*bus).users -= 1;
        if (*bus).users == 0 {
            exec::RemSemaphore(base, &raw mut (*bus).semaphore);
            exec::FreeMem(base, bus.cast(), size_of::<NanoBus>() as u32);
        }
        exec::Permit(base);
    }
}

impl MiggySdBus {
    /// Attach to a modern C provider or publish the same shared semaphore.
    pub fn open() -> Result<Self, MiggySdBusError> {
        let base = exec_base();
        // SAFETY: ExecBase nesting counters are readable without a lock.
        if unsafe { (*base).IDNestCnt } >= 0 { return Err(MiggySdBusError::WrongContext); }
        // SAFETY: C's NanoBus is allocated, found, counted, and removed under
        // Forbid. The name is reserved for this exact shared structure.
        unsafe {
            exec::Forbid(base);
            let result = (|| {
                if legacy_driver(base) { return Err(MiggySdBusError::LegacyDriver); }
                let found = exec::FindSemaphore(base, NAME.as_ptr().cast());
                let bus = if found.is_null() {
                    let created = exec::AllocMem(base, size_of::<NanoBus>() as u32,
                        t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<NanoBus>();
                    if created.is_null() { return Err(MiggySdBusError::NoMemory); }
                    exec::InitSemaphore(base, &raw mut (*created).semaphore);
                    ptr::copy_nonoverlapping(NAME.as_ptr(), (*created).name.as_mut_ptr(), NAME.len());
                    (*created).semaphore.ss_Link.ln_Name = (*created).name.as_mut_ptr().cast();
                    exec::AddSemaphore(base, &raw mut (*created).semaphore);
                    created
                } else {
                    let expected_name = found.cast::<u8>().wrapping_add(offset_of!(NanoBus, name));
                    if (*found).ss_Link.ln_Name.cast::<u8>() != expected_name {
                        return Err(MiggySdBusError::IncompatibleOwner);
                    }
                    found.cast::<NanoBus>()
                };
                if (*bus).users == u32::MAX { return Err(MiggySdBusError::Full); }
                (*bus).users += 1;
                Ok(Self(bus))
            })();
            exec::Permit(base);
            result
        }
    }
}

impl Drop for MiggySdBus {
    fn drop(&mut self) {
        // SAFETY: open() added one reference for this owner.
        unsafe { release_reference(self.0) }
    }
}
