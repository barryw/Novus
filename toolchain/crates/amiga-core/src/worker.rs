use crate::{Dos, exec_base};
use alloc::boxed::Box;
use amiga_sys::{dos, exec, types as t};
use core::{ffi::{CStr, c_void}, mem::size_of, ptr};

const STOP: u32 = u32::MAX;

#[repr(C)]
struct Shared {
    message: t::Message,
    operation: u32,
    commands: *mut t::MsgPort,
    data: *mut c_void,
    run: unsafe fn(*mut c_void, u32),
}

static mut ACTIVE: *mut Shared = ptr::null_mut();

/// Work performed by a separate AmigaDOS process.
///
/// `run` may use ordinary no_std Rust and open its own libraries. It must not
/// access ReAction objects or other state owned by the GUI process. A panic in
/// this callback ends the worker without replying and will prevent clean shutdown.
pub trait Work {
    /// Handles one submitted operation, storing its result in `self`.
    fn run(&mut self, operation: u32);
}

/// Failure to start one background worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerError {
    /// This process already has a live [`Worker`].
    Running,
    /// Exec could not create the reply or command port.
    Port,
    /// AmigaDOS could not create the worker process.
    Process,
}

/// One background AmigaDOS process with one in-flight job.
///
/// Only one `Worker` can exist per application process. Its data is accessible
/// to the owner only while idle. Drop waits for an in-flight job, then stops
/// the worker before freeing its code or data.
pub struct Worker<T: Work> {
    shared: Box<Shared>,
    data: Box<T>,
    replies: *mut t::MsgPort,
    busy: bool,
}

unsafe fn dispatch<T: Work>(data: *mut c_void, operation: u32) {
    // SAFETY: Worker owns T until the stop acknowledgement arrives.
    unsafe { (*data.cast::<T>()).run(operation) };
}

extern "C" fn worker_entry() {
    // SAFETY: spawn sets ACTIVE before CreateNewProcTagList can start us.
    let shared = unsafe { ptr::read_volatile(&raw const ACTIVE) };
    if shared.is_null() { return; }
    let base = exec_base();
    // SAFETY: the worker owns this port until STOP.
    let commands = unsafe { exec::CreateMsgPort(base) };
    unsafe {
        (*shared).commands = commands;
        if commands.is_null() { exec::Forbid(base); }
        exec::ReplyMsg(base, &mut (*shared).message);
    }
    if commands.is_null() { return; }
    loop {
        unsafe { exec::WaitPort(base, commands) };
        let message = unsafe { exec::GetMsg(base, commands) };
        if message.is_null() { continue; }
        if message != unsafe { &mut (*shared).message } {
            unsafe { exec::ReplyMsg(base, message) };
            continue;
        }
        let operation = unsafe { (*shared).operation };
        if operation == STOP {
            // SAFETY: acknowledgement under Forbid keeps caller code loaded
            // until this process has returned to DOS.
            unsafe {
                exec::DeleteMsgPort(base, commands);
                (*shared).commands = ptr::null_mut();
                exec::Forbid(base);
                exec::ReplyMsg(base, message);
            }
            return;
        }
        // SAFETY: the owner cannot touch data while this message is in flight.
        unsafe {
            ((*shared).run)((*shared).data, operation);
            exec::ReplyMsg(base, message);
        }
    }
}

impl<T: Work> Worker<T> {
    /// Starts a worker with its own 64 KiB stack and a static process name.
    ///
    /// `Dos` is used only to create the child process. The callback should
    /// open its own `Dos` handle before using AmigaDOS APIs.
    pub fn start(dos: &Dos, name: &'static CStr, data: T) -> Result<Self, WorkerError> {
        let base = exec_base();
        // SAFETY: replies belongs to this worker until Drop.
        let replies = unsafe { exec::CreateMsgPort(base) };
        if replies.is_null() { return Err(WorkerError::Port); }
        let mut data = Box::new(data);
        let mut shared = Box::new(Shared {
            // SAFETY: Message fields accept zero as an initial value.
            message: unsafe { core::mem::zeroed() },
            operation: 0,
            commands: ptr::null_mut(),
            data: (&mut *data as *mut T).cast(),
            run: dispatch::<T>,
        });
        shared.message.mn_ReplyPort = replies;
        shared.message.mn_Length = size_of::<Shared>() as u16;
        // SAFETY: Forbid serializes the one worker slot with other spawns.
        let occupied = unsafe {
            exec::Forbid(base);
            let occupied = !ptr::read_volatile(&raw const ACTIVE).is_null();
            if !occupied { ptr::write_volatile(&raw mut ACTIVE, &mut *shared); }
            exec::Permit(base);
            occupied
        };
        if occupied {
            unsafe { exec::DeleteMsgPort(base, replies) };
            return Err(WorkerError::Running);
        }
        let tags = [
            t::TagItem { ti_Tag: t::NP_Entry, ti_Data: worker_entry as *const () as u32 },
            t::TagItem { ti_Tag: t::NP_Name, ti_Data: name.as_ptr() as u32 },
            t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: 65_536 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: entry and name remain valid until STOP is acknowledged.
        let child = unsafe { dos::CreateNewProcTagList(dos.raw(), tags.as_ptr()) };
        if child.is_null() {
            unsafe {
                exec::Forbid(base);
                ptr::write_volatile(&raw mut ACTIVE, ptr::null_mut());
                exec::Permit(base);
                exec::DeleteMsgPort(base, replies);
            }
            return Err(WorkerError::Process);
        }
        // Startup handshake reports whether child created its command port.
        unsafe { exec::WaitPort(base, replies); exec::GetMsg(base, replies); }
        if shared.commands.is_null() {
            unsafe {
                exec::Forbid(base);
                ptr::write_volatile(&raw mut ACTIVE, ptr::null_mut());
                exec::Permit(base);
                exec::DeleteMsgPort(base, replies);
            }
            return Err(WorkerError::Port);
        }
        Ok(Self { shared, data, replies, busy: false })
    }

    /// Signal bit to include in the owner process's `Wait` mask.
    pub fn signal_mask(&self) -> u32 {
        // SAFETY: replies stays live until Drop.
        1u32 << unsafe { (*self.replies).mp_SigBit }
    }

    /// Returns `true` while a submitted job has not been polled complete.
    pub fn busy(&self) -> bool { self.busy }

    /// Returns data while worker is idle.
    pub fn data(&self) -> Option<&T> { (!self.busy).then_some(&self.data) }

    /// Returns mutable data while worker is idle, for preparing the next job.
    pub fn data_mut(&mut self) -> Option<&mut T> { (!self.busy).then_some(&mut self.data) }

    /// Submits one operation; returns `false` if another job is pending.
    pub fn submit(&mut self, operation: u32) -> bool {
        if self.busy || operation == STOP { return false; }
        self.shared.operation = operation;
        self.busy = true;
        // SAFETY: child owns message and data until its reply.
        unsafe { exec::PutMsg(exec_base(), self.shared.commands, &mut self.shared.message) };
        true
    }

    /// Collects one completed job without blocking; returns whether one ended.
    pub fn poll(&mut self) -> bool {
        if !self.busy { return false; }
        // SAFETY: only this worker replies to its private port.
        let message = unsafe { exec::GetMsg(exec_base(), self.replies) };
        if message.is_null() { return false; }
        self.busy = false;
        true
    }
}

impl<T: Work> Drop for Worker<T> {
    fn drop(&mut self) {
        let base = exec_base();
        if self.busy {
            unsafe { exec::WaitPort(base, self.replies); exec::GetMsg(base, self.replies); }
        }
        self.shared.operation = STOP;
        // SAFETY: child replies while Forbid prevents us from unloading it.
        unsafe {
            exec::PutMsg(base, self.shared.commands, &mut self.shared.message);
            exec::WaitPort(base, self.replies);
            exec::GetMsg(base, self.replies);
            exec::Forbid(base);
            ptr::write_volatile(&raw mut ACTIVE, ptr::null_mut());
            exec::Permit(base);
            exec::DeleteMsgPort(base, self.replies);
        }
    }
}
