use amiga_sys::{exec, exec_base, types as t};
use core::{ffi::CStr, mem::size_of, ptr};

/// Failure to acquire a named Exec semaphore without waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemaphoreError {
    /// Another task currently holds the semaphore.
    Busy,
    /// Exec could not allocate the semaphore and its permanent name.
    NoMemory,
}

/// Guard for a named Exec semaphore shared by independent Amiga processes.
///
/// The first caller publishes one public-memory semaphore that remains until
/// reboot, matching the Amiga C convention. Dropping this guard releases its
/// claim but does not remove the published semaphore. All users of a name must
/// follow that convention; removing it while another process uses it is unsafe.
pub struct NamedSemaphore(*mut t::SignalSemaphore);

impl NamedSemaphore {
    /// Attempts to claim `name` immediately; never waits for another task.
    pub fn try_acquire(name: &CStr) -> Result<Self, SemaphoreError> {
        let base = exec_base();
        // SAFETY: Forbid keeps Exec's semaphore list stable during lookup.
        let mut semaphore = unsafe {
            exec::Forbid(base);
            let found = exec::FindSemaphore(base, name.as_ptr().cast());
            exec::Permit(base);
            found
        };
        if semaphore.is_null() {
            let bytes = size_of::<t::SignalSemaphore>()
                .checked_add(name.to_bytes_with_nul().len())
                .and_then(|size| u32::try_from(size).ok())
                .ok_or(SemaphoreError::NoMemory)?;
            // SAFETY: public allocation outlives every process after AddSemaphore.
            let candidate = unsafe { exec::AllocVec(base, bytes, t::MEMF_PUBLIC | t::MEMF_CLEAR) }
                .cast::<t::SignalSemaphore>();
            if candidate.is_null() { return Err(SemaphoreError::NoMemory); }
            unsafe {
                exec::InitSemaphore(base, candidate);
                let stored_name = candidate.cast::<u8>().add(size_of::<t::SignalSemaphore>());
                ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(), stored_name,
                    name.to_bytes_with_nul().len());
                (*candidate).ss_Link.ln_Name = stored_name.cast();
                exec::Forbid(base);
                semaphore = exec::FindSemaphore(base, name.as_ptr().cast());
                if semaphore.is_null() {
                    exec::AddSemaphore(base, candidate);
                    semaphore = candidate;
                }
                exec::Permit(base);
                if semaphore != candidate { exec::FreeVec(base, candidate.cast()); }
            }
        }
        // SAFETY: published semaphore remains allocated; AttemptSemaphore is
        // nonblocking and a successful claim is released by Drop.
        if unsafe { exec::AttemptSemaphore(base, semaphore) } == 0 {
            Err(SemaphoreError::Busy)
        } else {
            Ok(Self(semaphore))
        }
    }
}

impl Drop for NamedSemaphore {
    fn drop(&mut self) {
        // SAFETY: this guard represents one successful AttemptSemaphore claim.
        unsafe { exec::ReleaseSemaphore(exec_base(), self.0) };
    }
}
