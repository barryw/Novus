use super::{Dos, baddr, is_ram};
use amiga_sys::{self as sys, types as t};
use core::{ffi::CStr, slice};

/// Registration state of a DOS device relative to an expected handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceRegistration {
    /// No DOS device has this name.
    Absent,
    /// Expected handler is registered but has no running task.
    Stopped,
    /// Expected handler has a running task.
    Running,
    /// Name belongs to another handler or its handler name is unreadable.
    Conflict,
}

/// Identity of a DOS handler task, valid only for comparison with DOS lists.
///
/// A handler can exit after this snapshot. Never dereference its port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceTask(*mut t::MsgPort);

fn matches_bstr(bytes: &[u8], expected: &[u8]) -> bool {
    bytes.len() == expected.len() && bytes.eq_ignore_ascii_case(expected)
}

impl Dos {
    /// Snapshots the task serving `device` without accessing its filesystem.
    ///
    /// `Some(None)` means absent or registered but stopped. `None` means the
    /// device list could not be locked. The task may exit after this call;
    /// use the value only with [`Dos::volume_for_task`].
    pub fn device_task(&self, device: &CStr) -> Option<Option<DeviceTask>> {
        let base = self.raw();
        let flags = t::LDF_DEVICES | t::LDF_READ;
        // SAFETY: read only under DOS list lock and unlock before returning.
        unsafe {
            let list = sys::LockDosList(base, flags);
            if list.is_null() { return None; }
            let entry = sys::FindDosEntry(base, list, device.as_ptr().cast(), t::LDF_DEVICES);
            let task = if entry.is_null() || (*entry).dol_Task.is_null() {
                None
            } else {
                Some(DeviceTask((*entry).dol_Task))
            };
            sys::UnLockDosList(base, flags);
            Some(task)
        }
    }

    /// Checks whether a DOS volume still references a snapped handler task.
    ///
    /// `None` means the volume list could not be locked. A false result does
    /// not prevent another program from mounting the device afterward.
    pub fn volume_for_task(&self, task: DeviceTask) -> Option<bool> {
        let base = self.raw();
        let flags = t::LDF_VOLUMES | t::LDF_READ;
        // SAFETY: DOS volume list remains locked while traversed.
        unsafe {
            let list = sys::LockDosList(base, flags);
            if list.is_null() { return None; }
            let mut entry = list;
            let mut found = false;
            loop {
                entry = sys::NextDosEntry(base, entry, t::LDF_VOLUMES);
                if entry.is_null() { break; }
                if (*entry).dol_Task == task.0 { found = true; break; }
            }
            sys::UnLockDosList(base, flags);
            Some(found)
        }
    }

    /// Waits up to `ticks` DOS ticks for a handler's old volume to disappear.
    ///
    /// Use after asking a handler to shut down. `None` means the volume list
    /// could not be inspected, `Some(false)` means it remained after timeout.
    /// This observes only the snapped task, not later replacement handlers.
    pub fn wait_volume_release(&self, task: DeviceTask, ticks: u32) -> Option<bool> {
        for _ in 0..ticks {
            if !self.volume_for_task(task)? { return Some(true); }
            // SAFETY: one DOS tick gives the old handler time to finish cleanup.
            unsafe { sys::Delay(self.raw(), 1) };
        }
        self.volume_for_task(task).map(|present| !present)
    }

    /// Inspects a DOS device without accessing its filesystem or remote server.
    ///
    /// Pass a device name without `:` and the expected handler path. Returns
    /// `None` if DOS cannot lock its device list; never treat that as absence.
    /// The returned snapshot can change after the list lock is released.
    pub fn device_registration(&self, device: &CStr, handler: &CStr) -> Option<DeviceRegistration> {
        let base = self.raw();
        let flags = t::LDF_DEVICES | t::LDF_READ;
        // SAFETY: list is unlocked before returning, including failure paths.
        unsafe {
            let list = sys::LockDosList(base, flags);
            if list.is_null() { return None; }
            let entry = sys::FindDosEntry(base, list, device.as_ptr().cast(), t::LDF_DEVICES);
            let result = if entry.is_null() {
                DeviceRegistration::Absent
            } else {
                let name = (*entry).dol_misc.dol_handler.dol_Handler;
                let ptr = baddr::<u8>(name.0 as u32);
                if name.is_null() || !is_ram(ptr) {
                    DeviceRegistration::Conflict
                } else {
                    let len = *ptr as usize;
                    let end = ptr.add(len);
                    if !is_ram(end) || !matches_bstr(slice::from_raw_parts(ptr.add(1), len), handler.to_bytes()) {
                        DeviceRegistration::Conflict
                    } else if (*entry).dol_Task.is_null() {
                        DeviceRegistration::Stopped
                    } else {
                        DeviceRegistration::Running
                    }
                }
            };
            sys::UnLockDosList(base, flags);
            Some(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::matches_bstr;

    #[test]
    fn handler_name_match_is_exact_and_ascii_case_insensitive() {
        assert!(matches_bstr(b"L:NFS-handler", b"L:nfs-handler"));
        assert!(!matches_bstr(b"L:nfs-handler2", b"L:nfs-handler"));
        assert!(!matches_bstr(b"L:other-handler", b"L:nfs-handler"));
    }
}
