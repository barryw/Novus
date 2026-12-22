use crate::RETURN_WARN;
use amiga_sys::exit::{Parent, Reserved, Tracked};
use amiga_sys::{exec, exec_base, types as t};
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
    /// There was no memory to list the ports for the program's end.
    NoMemory,
}

/// Owns public Exec ports for one application instance.
///
/// Port zero accepts requests shaped like the C Configgy launcher protocol:
/// `Message`, 32-bit section, 32-bit return code. Other ports reserve names
/// used by compatibility launchers. Drop removes all names and replies to
/// pending callers before deleting the ports; ports that are forgotten, or
/// still held when the program panics or exits, are given back the same way
/// when the program ends.
pub struct InstancePorts<const N: usize> {
    held: Tracked<HeldPorts<N>>,
}

/// Published ports, removed, drained and deleted once.
struct HeldPorts<const N: usize> {
    ports: [*mut t::MsgPort; N],
}

impl<const N: usize> Drop for HeldPorts<N> {
    fn drop(&mut self) {
        let base = exec_base();
        // SAFETY: removal stops new senders before queued requests are
        // drained. At the program's end the ports may signal a task that
        // has ended; delete_port allows for that.
        unsafe {
            exec::Forbid(base);
            for &port in &self.ports { exec::RemPort(base, port); }
            exec::Permit(base);
            drain(&self.ports, |_| RETURN_WARN);
            for &port in &self.ports { exec::delete_port(port); }
        }
    }
}

/// Replies to queued requests; calls `handle` only for the first port.
///
/// # Safety
/// Every port must be live.
unsafe fn drain(ports: &[*mut t::MsgPort], mut handle: impl FnMut(u32) -> i32) {
    let base = exec_base();
    for (index, &port) in ports.iter().enumerate() {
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

impl<const N: usize> InstancePorts<N> {
    /// Atomically checks conflicting names and publishes all requested ports.
    ///
    /// `names` must be distinct and retain static storage while registered.
    /// `conflicts` are checked but not registered, for legacy application names.
    pub fn claim(names: [&'static CStr; N], conflicts: &[&CStr]) -> Result<Self, InstanceError> {
        if N == 0 { return Err(InstanceError::NoPort); }
        let node = Reserved::<HeldPorts<N>>::new().ok_or(InstanceError::NoMemory)?;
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
            // SAFETY: the ports depend on nothing the program frees first.
            Ok(Self { held: unsafe { node.list(HeldPorts { ports }, Parent::NONE) } })
        }
    }

    /// Signals to include in the application's `Wait` mask.
    pub fn signal_mask(&self) -> u32 {
        self.held.ports.iter().fold(0, |mask, &port| {
            // SAFETY: every port stays live until this value drops.
            mask | (1u32 << unsafe { (*port).mp_SigBit })
        })
    }

    /// Replies to queued requests; calls `handle` only for primary port.
    ///
    /// The callback receives the requested section and returns an AmigaDOS
    /// return code. Requests on compatibility guard ports receive `RETURN_WARN`.
    pub fn drain(&self, handle: impl FnMut(u32) -> i32) {
        // SAFETY: every port stays live until this value drops.
        unsafe { drain(&self.held.ports, handle) }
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
    public_ports_present([name])[0]
}

/// Takes one snapshot of the named public Exec ports in input order.
///
/// Other tasks may change the port list after this call returns.
pub fn public_ports_present<const N: usize>(names: [&CStr; N]) -> [bool; N] {
    let base = exec_base();
    // SAFETY: no lookup waits or yields. Only presence bits escape Forbid.
    unsafe {
        exec::Forbid(base);
        let found = names.map(|name| !exec::FindPort(base, name.as_ptr().cast()).is_null());
        exec::Permit(base);
        found
    }
}

/// Signals Ctrl-C to the task owning a named public port, if present.
/// Lookup and signal are atomic against port removal.
pub fn stop_public_instance(name: &CStr) -> bool {
    let base = exec_base();
    // SAFETY: Forbid keeps the port and its signal task live through Signal.
    unsafe {
        exec::Forbid(base);
        let port = exec::FindPort(base, name.as_ptr().cast());
        if !port.is_null() { exec::Signal(base, (*port).mp_SigTask.cast(), t::SIGBREAKF_CTRL_C); }
        exec::Permit(base);
        !port.is_null()
    }
}
