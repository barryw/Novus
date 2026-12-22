use super::{Dos, baddr, is_ram};
use amiga_sys::{self as sys, types as t};
use core::{ffi::CStr, ptr, slice};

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

/// Outcome of asking a matching DOS file handler to exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerStop {
    /// No device with this name was registered.
    Absent,
    /// The device was registered but no process was serving it.
    Idle,
    /// The handler accepted shutdown. Its volume may still be draining.
    Accepted(DeviceTask),
}

/// Failure to send or complete a checked handler shutdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerStopError {
    /// The device belongs to another handler, or its handler name is unreadable.
    Conflict,
    /// The device list could not be locked.
    Inspect,
    /// A reply port or packet could not be allocated.
    NoMemory,
    /// The handler refused the packet; the value is its DOS error code.
    Refused(i32),
}

fn matches_bstr(bytes: &[u8], expected: &[u8]) -> bool {
    bytes.len() == expected.len() && bytes.eq_ignore_ascii_case(expected)
}

// SAFETY: callers hold the DOS devices list lock and pass a live device entry.
unsafe fn handler_name_matches(entry: *mut t::DosList, expected: &[u8], filename: bool) -> bool {
    let address = unsafe { (*entry).dol_misc.dol_handler.dol_Handler };
    let ptr = baddr::<u8>(address.0 as u32);
    if expected.is_empty() || !is_ram(ptr) { return false; }
    let len = unsafe { *ptr } as usize;
    if !is_ram(ptr.wrapping_add(len)) { return false; }
    let name = unsafe { slice::from_raw_parts(ptr.add(1), len) };
    let actual = if filename {
        name.rsplit(|b| matches!(b, b'/' | b':')).next().unwrap_or_default()
    } else { name };
    matches_bstr(actual, expected)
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
            } else if !handler_name_matches(entry, handler.to_bytes(), false) {
                DeviceRegistration::Conflict
            } else if (*entry).dol_Task.is_null() {
                DeviceRegistration::Stopped
            } else {
                DeviceRegistration::Running
            };
            sys::UnLockDosList(base, flags);
            Some(result)
        }
    }

    /// Sends ACTION_DIE to a running file handler without starting a stopped one.
    ///
    /// Supply the device name without a colon. An expected handler containing a
    /// colon or slash matches the whole path; a filename matches the last part.
    /// A private reply port keeps other DOS replies out of this exchange.
    /// The returned task identity is valid only for DOS volume-list comparisons.
    pub fn stop_file_handler(&self, device: &CStr, handler: &CStr) -> Result<HandlerStop, HandlerStopError> {
        let base = self.raw();
        let exec = sys::exec_base();
        let flags = t::LDF_DEVICES | t::LDF_READ;
        let expected = handler.to_bytes();
        let filename = !expected.iter().any(|b| matches!(b, b':' | b'/'));
        // SAFETY: AllocDosObject returns an initialized packet (sp_Pkt), paired
        // with FreeDosObject. SendPkt queues it while the registration is locked
        // and the handler cannot exit between reading dol_Task and posting.
        unsafe {
            let replies = sys::exec::CreateMsgPort(exec);
            if replies.is_null() { return Err(HandlerStopError::NoMemory); }
            let packet = sys::dos::AllocDosObject(base, t::DOS_STDPKT, ptr::null()).cast::<t::DosPacket>();
            if packet.is_null() {
                sys::exec::DeleteMsgPort(exec, replies);
                return Err(HandlerStopError::NoMemory);
            }
            (*packet).dp_Type = t::ACTION_DIE as i32;
            let list = sys::LockDosList(base, flags);
            let result = if list.is_null() {
                Err(HandlerStopError::Inspect)
            } else {
                let entry = sys::FindDosEntry(base, list, device.as_ptr().cast(), t::LDF_DEVICES);
                sys::exec::Forbid(exec);
                let result = if entry.is_null() {
                    Ok(HandlerStop::Absent)
                } else if !handler_name_matches(entry, expected, filename) {
                    Err(HandlerStopError::Conflict)
                } else if (*entry).dol_Task.is_null() {
                    Ok(HandlerStop::Idle)
                } else {
                    let task = (*entry).dol_Task;
                    sys::dos::SendPkt(base, packet, task, replies);
                    Ok(HandlerStop::Accepted(DeviceTask(task)))
                };
                sys::exec::Permit(exec);
                sys::UnLockDosList(base, flags);
                result
            };
            // Teardown may take the DOS list write lock before replying.
            let result = if matches!(result, Ok(HandlerStop::Accepted(_))) {
                sys::exec::WaitPort(exec, replies);
                sys::exec::GetMsg(exec, replies);
                if (*packet).dp_Res1 == 0 {
                    Err(HandlerStopError::Refused((*packet).dp_Res2))
                } else { result }
            } else { result };
            sys::dos::FreeDosObject(base, t::DOS_STDPKT, packet.cast());
            sys::exec::DeleteMsgPort(exec, replies);
            result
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
