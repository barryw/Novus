use crate::Dos;
use alloc::boxed::Box;
use amiga_sys::exit::{Parent, Reserved, Tracked};
use amiga_sys::{dos, exec, exec_base, types as t};
use core::{ffi::{CStr, c_void}, marker::PhantomData, mem::size_of, ptr};

const STOP: u32 = u32::MAX;

#[repr(C)]
struct Shared {
    message: t::Message,
    operation: u32,
    commands: *mut t::MsgPort,
    data: *mut c_void,
    run: unsafe fn(*mut c_void, u32),
    /// The worker's process, set when it starts.
    task: *mut t::Task,
    /// The worker's entry frame, which a panic in a job returns to.
    frame: u32,
    /// Set by the worker when a job panicked; the worker has then ended.
    panicked: bool,
}

static mut ACTIVE: *mut Shared = ptr::null_mut();
static mut HANDLER: bool = false;

unsafe extern "C" {
    /// Restores the stack pointer of an entry frame and returns from it
    /// (crt0; the frame holds D2-D7/A2-A6, as the worker's entry pushes them).
    fn __amiga_thread_leave(frame: u32) -> !;
    /// Adds a quiesce, cleanup and abort handler to the program's end (crt0).
    /// The caller holds Forbid. Zero when the table is full.
    fn __amiga_register_exit_handlers(quiesce: unsafe extern "C" fn(), cleanup: unsafe extern "C" fn(), abort_worker: unsafe extern "C" fn()) -> u32;
}

/// Work performed by a separate AmigaDOS process.
///
/// `run` may use ordinary no_std Rust and open its own libraries. It must not
/// access ReAction objects or other state owned by the GUI process. A panic in
/// `run` ends the worker, not the program: the owner sees the job end, and
/// [`Worker::panicked`] then says so.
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
    /// There was no memory to list the worker for the program's end.
    NoMemory,
    /// The program's table of exit handlers is full, so a panic in the
    /// worker could not be handled.
    Handlers,
}

/// One background AmigaDOS process with one in-flight job.
///
/// Only one `Worker` can exist per application process. Its data is accessible
/// to the owner only while idle. Dropping it, or the program's end if it is
/// forgotten, waits for an in-flight job, then stops the worker before freeing
/// its code or data. The data is moved to the worker's process, so it must be
/// `Send` and own everything it uses (`'static`).
pub struct Worker<T: Work + Send + 'static> {
    held: Tracked<HeldWorker>,
    shared: *mut Shared,
    data: *mut T,
    replies: *mut t::MsgPort,
    _data: PhantomData<T>,
}

/// A worker to stop, listed by [`amiga_sys::exit`]: its shared block, its
/// data, the owner's reply port, and whether a job is in flight.
struct HeldWorker {
    shared: *mut Shared,
    data: *mut c_void,
    drop_data: unsafe fn(*mut c_void),
    replies: *mut t::MsgPort,
    busy: bool,
}

impl HeldWorker {
    /// Takes the worker's next reply off the owner's port.
    ///
    /// # Safety
    /// A reply must be on its way.
    unsafe fn take_reply(&self, adopted: bool) {
        let base = exec_base();
        // SAFETY: the port is the owner's; only the worker replies to it.
        unsafe {
            if adopted {
                exec::WaitPort(base, self.replies);
                exec::GetMsg(base, self.replies);
            } else {
                // No signal could be had to wait with: ask until it is there.
                while exec::GetMsg(base, self.replies).is_null() {}
            }
        }
    }
}

impl Drop for HeldWorker {
    fn drop(&mut self) {
        let base = exec_base();
        // SAFETY: the shared block, data and port are this value's. The
        // worker replies to each message once; after the STOP reply, given
        // under Forbid, it only returns to DOS, so nothing it uses is freed
        // under it. At exit the owner's port may signal a task that has
        // ended: it is made to signal this one.
        unsafe {
            let adopted = exec::adopt_port(self.replies);
            if self.busy {
                self.take_reply(adopted);
            }
            if !(*self.shared).panicked {
                (*self.shared).operation = STOP;
                exec::PutMsg(base, (*self.shared).commands, &mut (*self.shared).message);
                self.take_reply(adopted);
            }
            exec::Forbid(base);
            ptr::write_volatile(&raw mut ACTIVE, ptr::null_mut());
            exec::Permit(base);
            exec::delete_port(self.replies);
            (self.drop_data)(self.data);
            drop(Box::from_raw(self.shared));
        }
    }
}

unsafe fn dispatch<T: Work>(data: *mut c_void, operation: u32) {
    // SAFETY: Worker owns T until the stop acknowledgement arrives.
    unsafe { (*data.cast::<T>()).run(operation) };
}

unsafe fn drop_data<T>(data: *mut c_void) {
    // SAFETY: the data was boxed by Worker::start and is dropped once.
    drop(unsafe { Box::from_raw(data.cast::<T>()) });
}

/// The worker process's entry: keeps D2-D7/A2-A6 in a frame that a panic
/// in a job returns to, and returns to DOS from it.
#[unsafe(naked)]
unsafe extern "C" fn worker_entry() {
    core::arch::naked_asm!(
        "movem.l %d2-%d7/%a2-%a6,-(%sp)",
        "move.l %sp,-(%sp)",
        "jsr {body}",
        "addq.l #4,%sp",
        "movem.l (%sp)+,%d2-%d7/%a2-%a6",
        "moveq #0,%d0",
        "rts",
        body = sym worker_body,
    );
}

extern "C" fn worker_body(frame: u32) {
    // SAFETY: start sets ACTIVE before CreateNewProcTagList can start us.
    let shared = unsafe { ptr::read_volatile(&raw const ACTIVE) };
    if shared.is_null() { return; }
    let base = exec_base();
    // SAFETY: the worker owns its command port until STOP; the owner waits
    // for the startup reply before it reads the shared block.
    unsafe {
        (*shared).task = exec::FindTask(base, ptr::null());
        (*shared).frame = frame;
        let commands = exec::CreateMsgPort(base);
        (*shared).commands = commands;
        if commands.is_null() { exec::Forbid(base); }
        exec::ReplyMsg(base, &mut (*shared).message);
        if commands.is_null() { return; }
    }
    let commands = unsafe { (*shared).commands };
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

unsafe extern "C" fn nothing() {}

/// The program's abort handler: a panic (or exit) in the worker's process
/// ends the worker, replying its job, instead of the program.
unsafe extern "C" fn worker_abort() {
    let base = exec_base();
    // SAFETY: ACTIVE is set while a worker lives, and only its own process
    // gets past the task check. Its command port is its own. Forbid keeps
    // the owner from freeing the code until this process has returned to
    // DOS, which ends the Forbid.
    unsafe {
        let shared = ptr::read_volatile(&raw const ACTIVE);
        if shared.is_null() || (*shared).task != exec::FindTask(base, ptr::null()) {
            return;
        }
        (*shared).panicked = true;
        if !(*shared).commands.is_null() {
            exec::DeleteMsgPort(base, (*shared).commands);
            (*shared).commands = ptr::null_mut();
        }
        let frame = (*shared).frame;
        exec::Forbid(base);
        exec::ReplyMsg(base, &mut (*shared).message);
        __amiga_thread_leave(frame)
    }
}

/// Adds [`worker_abort`] to the program's end, once.
fn register_abort() -> bool {
    let base = exec_base();
    // SAFETY: the registration is made under Forbid, as crt0 asks.
    unsafe {
        exec::Forbid(base);
        let registered = HANDLER || __amiga_register_exit_handlers(nothing, nothing, worker_abort) != 0;
        HANDLER = registered;
        exec::Permit(base);
        registered
    }
}

impl<T: Work + Send + 'static> Worker<T> {
    /// Starts a worker with its own 64 KiB stack and a static process name.
    ///
    /// `Dos` is used only to create the child process. The callback should
    /// open its own `Dos` handle before using AmigaDOS APIs. Its process has
    /// no local Shell variables of its own; `std::env` gives it the program's.
    pub fn start(dos: &Dos, name: &'static CStr, data: T) -> Result<Self, WorkerError> {
        let base = exec_base();
        if !register_abort() { return Err(WorkerError::Handlers); }
        // The boxes come first: an allocation that fails ends the program,
        // and nothing taken from the system may be held, untracked, then.
        let data = Box::new(data);
        let shared = Box::new(Shared {
            // SAFETY: Message fields accept zero as an initial value.
            message: unsafe { core::mem::zeroed() },
            operation: 0,
            commands: ptr::null_mut(),
            data: ptr::null_mut(),
            run: dispatch::<T>,
            task: ptr::null_mut(),
            frame: 0,
            panicked: false,
        });
        let Some(node) = Reserved::<HeldWorker>::new() else { return Err(WorkerError::NoMemory) };
        // SAFETY: replies belongs to this worker until it is stopped.
        let replies = unsafe { exec::CreateMsgPort(base) };
        if replies.is_null() { return Err(WorkerError::Port); }
        let data = Box::into_raw(data);
        let shared = Box::into_raw(shared);
        // SAFETY: the block is this function's.
        unsafe { (*shared).data = data.cast() };
        // Gives back what was made when the worker does not start.
        let fail = move |error| {
            // SAFETY: nothing else has the port, the data or the block.
            unsafe {
                exec::DeleteMsgPort(base, replies);
                drop(Box::from_raw(data));
                drop(Box::from_raw(shared));
            }
            Err(error)
        };
        // SAFETY: the block is this function's until the worker has it.
        unsafe {
            (*shared).message.mn_ReplyPort = replies;
            (*shared).message.mn_Length = size_of::<Shared>() as u16;
        }
        // SAFETY: Forbid serializes the one worker slot with other spawns.
        let occupied = unsafe {
            exec::Forbid(base);
            let occupied = !ptr::read_volatile(&raw const ACTIVE).is_null();
            if !occupied { ptr::write_volatile(&raw mut ACTIVE, shared); }
            exec::Permit(base);
            occupied
        };
        if occupied { return fail(WorkerError::Running); }
        let vacate = || {
            // SAFETY: the slot is this worker's.
            unsafe {
                exec::Forbid(base);
                ptr::write_volatile(&raw mut ACTIVE, ptr::null_mut());
                exec::Permit(base);
            }
        };
        // No copy of the local Shell variables: dos.library 47 loses the new
        // process and its stack when it cannot make one (toolchain/OS_DEFECTS.md).
        // `std::env` gives a worker the program's environment without it.
        let tags = [
            t::TagItem { ti_Tag: t::NP_Entry, ti_Data: worker_entry as *const () as u32 },
            t::TagItem { ti_Tag: t::NP_Name, ti_Data: name.as_ptr() as u32 },
            t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: 65_536 },
            t::TagItem { ti_Tag: t::NP_CopyVars, ti_Data: 0 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: entry and name remain valid until STOP is acknowledged.
        let child = unsafe { dos::CreateNewProcTagList(dos.raw(), tags.as_ptr()) };
        if child.is_null() {
            vacate();
            return fail(WorkerError::Process);
        }
        // Startup handshake reports whether child created its command port.
        unsafe { exec::WaitPort(base, replies); exec::GetMsg(base, replies); }
        if unsafe { (*shared).commands }.is_null() {
            vacate();
            return fail(WorkerError::Port);
        }
        let state = HeldWorker { shared, data: data.cast(), drop_data: drop_data::<T>, replies, busy: false };
        // SAFETY: the worker depends on nothing the program frees before it.
        let held = unsafe { node.list(state, Parent::NONE) };
        Ok(Self { held, shared, data, replies, _data: PhantomData })
    }

    /// Signal bit to include in the owner process's `Wait` mask.
    pub fn signal_mask(&self) -> u32 {
        // SAFETY: replies stays live until the worker is stopped.
        1u32 << unsafe { (*self.replies).mp_SigBit }
    }

    /// Returns `true` while a submitted job has not been polled complete.
    pub fn busy(&self) -> bool { self.held.busy }

    /// True once a job has panicked. The worker has then ended: it takes no
    /// more jobs, and its data holds what the job left.
    pub fn panicked(&self) -> bool {
        // SAFETY: the worker writes the flag before its last reply, and the
        // owner reads it only while idle.
        !self.held.busy && unsafe { (*self.shared).panicked }
    }

    /// Returns data while worker is idle.
    pub fn data(&self) -> Option<&T> {
        // SAFETY: the worker does not touch the data while idle.
        (!self.held.busy).then(|| unsafe { &*self.data })
    }

    /// Returns mutable data while worker is idle, for preparing the next job.
    pub fn data_mut(&mut self) -> Option<&mut T> {
        // SAFETY: as for `data`.
        (!self.held.busy).then(|| unsafe { &mut *self.data })
    }

    /// Submits one operation; returns `false` if another job is pending or
    /// the worker has ended after a panic.
    pub fn submit(&mut self, operation: u32) -> bool {
        if self.held.busy || operation == STOP || self.panicked() { return false; }
        // SAFETY: the worker reads the block only when it has the message.
        unsafe {
            (*self.shared).operation = operation;
            self.held.busy = true;
            exec::PutMsg(exec_base(), (*self.shared).commands, &mut (*self.shared).message);
        }
        true
    }

    /// Collects one completed job without blocking; returns whether one ended.
    pub fn poll(&mut self) -> bool {
        if !self.held.busy { return false; }
        // SAFETY: only this worker replies to its private port.
        let message = unsafe { exec::GetMsg(exec_base(), self.replies) };
        if message.is_null() { return false; }
        self.held.busy = false;
        true
    }
}
