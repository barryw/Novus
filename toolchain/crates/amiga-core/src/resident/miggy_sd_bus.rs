//! Shared Miggy1200 SD DMA register lock, compatible with the C NanoBus.

use amiga_sys::{exec, exec_base, types as t};
use core::{mem::size_of, ptr};
use super::miggy_semaphore::{SharedBus, BusRef};

const NAME: &[u8; 18] = b"NanoMig SD DMA v1\0";

type NanoBus = SharedBus<24>;

const _: () = assert!(size_of::<NanoBus>() == 74);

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
pub struct MiggySdBus(BusRef<24>);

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
            exec::ObtainSemaphore(base, &raw mut (*bus.0.as_ptr()).semaphore);
        }
        self.0 = bus.0.as_ptr();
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

impl MiggySdBus {
    /// Attach to a modern C provider or publish the same shared semaphore.
    pub fn open() -> Result<Self, MiggySdBusError> {
        BusRef::open(NAME, |base| {
            // SAFETY: BusRef calls its compatibility check under Forbid.
            if unsafe { legacy_driver(base) } { Err(MiggySdBusError::LegacyDriver) } else { Ok(()) }
        }).map(Self)
    }
}
