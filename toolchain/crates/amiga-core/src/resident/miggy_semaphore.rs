//! Shared binary layout of the Miggy1200 C register-bank semaphores.
use super::MiggySdBusError;
use amiga_sys::{exec, exec_base, types as t};
use core::{
    mem::{offset_of, size_of},
    ptr,
};

#[repr(C)]
pub(super) struct SharedBus<const N: usize> {
    pub(super) semaphore: t::SignalSemaphore,
    users: u32,
    name: [u8; N],
}

const _: () = {
    assert!(offset_of!(SharedBus<24>, users) == 46);
    assert!(offset_of!(SharedBus<24>, name) == 50);
};

pub(super) struct BusRef<const N: usize>(*mut SharedBus<N>);

impl<const N: usize> BusRef<N> {
    pub(super) fn as_ptr(&self) -> *mut SharedBus<N> {
        self.0
    }

    pub(super) fn open(
        name: &'static [u8],
        check: impl FnOnce(*mut t::ExecBase) -> Result<(), MiggySdBusError>,
    ) -> Result<Self, MiggySdBusError> {
        assert!(name.len() <= N && name.last() == Some(&0));
        let base = exec_base();
        // SAFETY: the original C providers use Forbid for lookup, reference
        // counts and publication. References keep the semaphore and name live.
        unsafe {
            if (*base).IDNestCnt >= 0 {
                return Err(MiggySdBusError::WrongContext);
            }
            exec::Forbid(base);
            let result = (|| {
                check(base)?;
                let found = exec::FindSemaphore(base, name.as_ptr().cast());
                let bus = if found.is_null() {
                    let created = exec::AllocMem(
                        base,
                        size_of::<SharedBus<N>>() as u32,
                        t::MEMF_PUBLIC | t::MEMF_CLEAR,
                    )
                    .cast::<SharedBus<N>>();
                    if created.is_null() {
                        return Err(MiggySdBusError::NoMemory);
                    }
                    exec::InitSemaphore(base, &raw mut (*created).semaphore);
                    let dest = (&raw mut (*created).name).cast::<u8>();
                    ptr::copy_nonoverlapping(name.as_ptr(), dest, name.len());
                    (*created).semaphore.ss_Link.ln_Name = dest.cast();
                    exec::AddSemaphore(base, &raw mut (*created).semaphore);
                    created
                } else {
                    let expected = found
                        .cast::<u8>()
                        .wrapping_add(offset_of!(SharedBus<N>, name));
                    if (*found).ss_Link.ln_Name.cast::<u8>() != expected {
                        return Err(MiggySdBusError::IncompatibleOwner);
                    }
                    found.cast::<SharedBus<N>>()
                };
                if (*bus).users == u32::MAX {
                    return Err(MiggySdBusError::Full);
                }
                (*bus).users += 1;
                Ok(Self(bus))
            })();
            exec::Permit(base);
            result
        }
    }
}

impl<const N: usize> Drop for BusRef<N> {
    fn drop(&mut self) {
        // SAFETY: one reference per owner. The last removes the public
        // semaphore under Forbid before releasing the C-sized allocation.
        unsafe {
            let base = exec_base();
            exec::Forbid(base);
            (*self.0).users -= 1;
            if (*self.0).users == 0 {
                exec::RemSemaphore(base, &raw mut (*self.0).semaphore);
                exec::FreeMem(base, self.0.cast(), size_of::<SharedBus<N>>() as u32);
            }
            exec::Permit(base);
        }
    }
}
