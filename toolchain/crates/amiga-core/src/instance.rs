use crate::{RETURN_WARN, exec_base};
use amiga_sys::{exec, types as t};
use core::{ffi::CStr, mem::size_of, ptr};

#[repr(C)]
struct Request {
    message: t::Message,
    section: u32,
    result: i32,
}

const _: () = assert!(size_of::<Request>() == 28);

/// Failure to register named public Exec ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceError {
    /// Another process owns one of the requested or conflicting names.
    Running,
    /// Exec could not create every required message port.
    NoPort,
}

/// Owns public Exec ports for one application instance.
///
/// Port zero accepts requests shaped like the C Configgy launcher protocol:
/// `Message`, 32-bit section, 32-bit return code. Other ports reserve names
/// used by compatibility launchers. Drop removes all names and replies to
/// pending callers before deleting the ports.
pub struct InstancePorts<const N: usize> {
    ports: [*mut t::MsgPort; N],
}

impl<const N: usize> InstancePorts<N> {
    /// Atomically checks conflicting names and publishes all requested ports.
    ///
    /// `names` must be distinct and retain static storage while registered.
    /// `conflicts` are checked but not registered, for legacy application names.
    pub fn claim(names: [&'static CStr; N], conflicts: &[&CStr]) -> Result<Self, InstanceError> {
        if N == 0 { return Err(InstanceError::NoPort); }
        let base = exec_base();
        let mut ports = [ptr::null_mut(); N];
        for port in &mut ports {
            // SAFETY: each created port is either registered below or deleted here.
            *port = unsafe { exec::CreateMsgPort(base) };
            if port.is_null() {
                for &created in &ports {
                    if !created.is_null() { unsafe { exec::DeleteMsgPort(base, created) }; }
                }
                return Err(InstanceError::NoPort);
            }
        }
        // SAFETY: Forbid makes the check and all AddPort calls one operation.
        let running = unsafe {
            exec::Forbid(base);
            let found = names.iter().chain(conflicts.iter())
                .any(|name| !exec::FindPort(base, name.as_ptr().cast()).is_null());
            if !found {
                for (&port, name) in ports.iter().zip(names) {
                    (*port).mp_Node.ln_Name = name.as_ptr().cast_mut().cast();
                    exec::AddPort(base, port);
                }
            }
            exec::Permit(base);
            found
        };
        if running {
            for port in ports { unsafe { exec::DeleteMsgPort(base, port) }; }
            Err(InstanceError::Running)
        } else {
            Ok(Self { ports })
        }
    }

    /// Signals to include in the application's `Wait` mask.
    pub fn signal_mask(&self) -> u32 {
        self.ports.iter().fold(0, |mask, &port| {
            // SAFETY: every port stays live until this value drops.
            mask | (1u32 << unsafe { (*port).mp_SigBit })
        })
    }

    /// Replies to queued requests; calls `handle` only for primary port.
    ///
    /// The callback receives the requested section and returns an AmigaDOS
    /// return code. Requests on compatibility guard ports receive `RETURN_WARN`.
    pub fn drain(&self, mut handle: impl FnMut(u32) -> i32) {
        let base = exec_base();
        for (index, &port) in self.ports.iter().enumerate() {
            loop {
                // SAFETY: each message stays in sender memory until ReplyMsg.
                let message = unsafe { exec::GetMsg(base, port) };
                if message.is_null() { break; }
                if unsafe { (*message).mn_Length as usize } == size_of::<Request>() {
                    let request = message.cast::<Request>();
                    unsafe { (*request).result = if index == 0 { handle((*request).section) } else { RETURN_WARN }; }
                }
                unsafe { exec::ReplyMsg(base, message) };
            }
        }
    }
}

impl<const N: usize> Drop for InstancePorts<N> {
    fn drop(&mut self) {
        let base = exec_base();
        // SAFETY: removal stops new senders before queued requests are drained.
        unsafe {
            exec::Forbid(base);
            for &port in &self.ports { exec::RemPort(base, port); }
            exec::Permit(base);
        }
        self.drain(|_| RETURN_WARN);
        for &port in &self.ports { unsafe { exec::DeleteMsgPort(base, port) }; }
    }
}

/// Sends one section request to an existing instance, if its port exists.
///
/// This waits for its reply. The receiving process must drain its port before
/// shutting down. Uses the Configgy C launcher message layout for interop.
pub fn forward_instance(name: &CStr, section: u32) -> Option<i32> {
    let base = exec_base();
    // SAFETY: reply is private to this synchronous call and deleted afterward.
    let reply = unsafe { exec::CreateMsgPort(base) };
    if reply.is_null() { return None; }
    let mut request = Request {
        // SAFETY: all Message fields accept null/zero initialization.
        message: unsafe { core::mem::zeroed() },
        section,
        result: RETURN_WARN,
    };
    request.message.mn_ReplyPort = reply;
    request.message.mn_Length = size_of::<Request>() as u16;
    // SAFETY: FindPort and PutMsg are atomic under Forbid; target replies
    // before freeing the sender's stack-allocated request.
    let found = unsafe {
        exec::Forbid(base);
        let target = exec::FindPort(base, name.as_ptr().cast());
        if !target.is_null() { exec::PutMsg(base, target, &mut request.message); }
        exec::Permit(base);
        !target.is_null()
    };
    if found {
        unsafe { exec::WaitPort(base, reply); exec::GetMsg(base, reply); }
    }
    unsafe { exec::DeleteMsgPort(base, reply) };
    found.then_some(request.result)
}

/// Checks whether Exec has a named public message port.
pub fn public_port_exists(name: &CStr) -> bool {
    let base = exec_base();
    // SAFETY: Forbid keeps the port list stable until Permit.
    unsafe {
        exec::Forbid(base);
        let found = !exec::FindPort(base, name.as_ptr().cast()).is_null();
        exec::Permit(base);
        found
    }
}
