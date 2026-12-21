//! Units, request queues, and unit tasks for `#[amiga_device]`.
//!
//! Each open unit has a [`t::Unit`] whose message port queues requests for
//! the unit's own Exec task. `BeginIO` runs a quick command at once when the
//! unit is idle; otherwise it queues the request and the unit task runs it and
//! replies. A unit runs one command at a time, so a handler has the unit's
//! state to itself.
//!
//! `BeginIO` and `AbortIO` may be called from any task or from an interrupt.
//! They touch shared fields only inside `Disable`, never allocate, and never
//! wait. `OpenDevice` and `CloseDevice` run under `Forbid` on the caller's
//! task: they allocate a unit and start its task, or tell the task to end
//! and wait until it has.
//!
//! A handler that panics ends its request with `IOERR_ABORTED`. The device
//! is then broken: it opens no more units, runs no more handlers (their
//! requests end with `IOERR_ABORTED` too), and each unit task replies its
//! queued requests the same way and ends. Closing still frees every unit.

use super::miggy_sd_bus::{HeldSdBus, MiggySdBus, MiggySdBusError};
use super::{DeviceContext, broken, catch};
use amiga_sys::{exec, exec_base, types as t};
use core::mem::{MaybeUninit, align_of, size_of};
use core::ptr::{self, null, null_mut, read_volatile};

/// What an `#[amiga_device]` definition gives the device runtime.
pub trait DeviceDefinition: 'static {
    /// State of one open unit, made when the unit first opens
    /// and dropped when it last closes.
    type Unit;
    /// Number of units; unit numbers run from zero.
    const UNITS: u32;
    /// Whether a unit accepts only one opener at a time.
    const EXCLUSIVE: bool;
    /// Stack size of each unit task in bytes.
    const STACK: u32;
    /// `NSDEVTYPE_*` value that `NSCMD_DEVICEQUERY` reports.
    const DEVICE_TYPE: u16;
    /// Zero-terminated list of supported commands for `NSCMD_DEVICEQUERY`.
    const COMMANDS: &'static [u16];
    /// `Some(true)` for a quick command, `Some(false)` for a queued one, and
    /// `None` for a command the definition does not handle.
    fn mode(command: u16) -> Option<bool>;
    /// Runs one command of the definition with the unit's state.
    fn run(unit: &mut Self::Unit, request: &mut Request);
}

/// Device base that Exec passed to a vector in `A6`. Only assembly makes one.
#[repr(transparent)]
pub struct DeviceHandle(*mut DeviceContext);

/// I/O request that Exec passed to a vector in `A1`. Only assembly makes one.
#[repr(transparent)]
pub struct RequestHandle(*mut t::IORequest);

/// One I/O request, as a command handler sees it.
pub struct Request<'a> {
    io: *mut t::IORequest,
    worker_bus: Option<&'a mut HeldSdBus>,
}

mod sealed {
    pub trait Sealed {}
}

/// Result types a command handler may return.
///
/// `i8` is the `io_Error` value. `Result<u32, i8>` sets `io_Actual` from `Ok`;
/// `Result<(), i8>` leaves it alone.
pub trait Outcome: sealed::Sealed {
    #[doc(hidden)]
    fn finish(self, request: &mut Request);
}

impl sealed::Sealed for i8 {}
impl Outcome for i8 {
    fn finish(self, request: &mut Request) {
        request.set_error(self);
    }
}

impl sealed::Sealed for Result<(), i8> {}
impl Outcome for Result<(), i8> {
    fn finish(self, request: &mut Request) {
        request.set_error(self.err().unwrap_or(0));
    }
}

impl sealed::Sealed for Result<u32, i8> {}
impl Outcome for Result<u32, i8> {
    fn finish(self, request: &mut Request) {
        match (self, request.standard()) {
            (Ok(actual), Some(standard)) => {
                // SAFETY: `standard` checked that the request is an IOStdReq.
                unsafe { (*standard).io_Actual = actual };
                request.set_error(0);
            }
            (Ok(_), None) => request.set_error(t::IOERR_BADLENGTH as i8),
            (Err(error), _) => request.set_error(error),
        }
    }
}

impl Request<'_> {
    /// Claim the shared Miggy1200 SD/CD DMA register bank for this callback.
    /// A worker releases its claim on return or resident panic. Inline
    /// BeginIO handlers cannot wait and receive `WrongContext`.
    pub fn with_sd_bus<R>(&mut self, bus: &MiggySdBus, call: impl FnOnce() -> R)
        -> Result<R, MiggySdBusError>
    {
        self.worker_bus.as_deref_mut().ok_or(MiggySdBusError::WrongContext)?.with_lock(bus, call)
    }

    /// The request's `io_Command`.
    pub fn command(&self) -> u16 {
        // SAFETY: the runtime makes a Request only for a live request.
        unsafe { (*self.io).io_Command }
    }

    fn set_error(&mut self, error: i8) {
        // SAFETY: the request is live and owned by the device until replied.
        unsafe { (*self.io).io_Error = error };
    }

    /// The request as an `IOStdReq`, unless its `mn_Length` says it is shorter.
    /// Requests with `mn_Length` zero are trusted, as Exec devices always have.
    fn standard(&self) -> Option<*mut t::IOStdReq> {
        // SAFETY: the request is live; `mn_Length` is in its Message header.
        let length = usize::from(unsafe { (*self.io).io_Message.mn_Length });
        (length == 0 || length >= size_of::<t::IOStdReq>()).then_some(self.io.cast())
    }

    /// Validated `io_Offset`, `io_Data`, and `io_Length`.
    fn payload(&self) -> Result<(u32, *mut u8, usize), i8> {
        let standard = self.standard().ok_or(t::IOERR_BADLENGTH as i8)?;
        // SAFETY: `standard` checked that the request is an IOStdReq.
        let (offset, data, length) = unsafe { ((*standard).io_Offset, (*standard).io_Data.cast::<u8>(), (*standard).io_Length) };
        if length > i32::MAX as u32 {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        if length != 0 && data.is_null() {
            return Err(t::IOERR_BADADDRESS as i8);
        }
        Ok((offset, if length == 0 { ptr::NonNull::dangling().as_ptr() } else { data }, length as usize))
    }

    /// Runs a handler that takes no request fields.
    pub fn plain<R: Outcome>(&mut self, call: impl FnOnce() -> R) {
        call().finish(self);
    }

    /// Runs a handler that takes `io_Offset`.
    pub fn offset<R: Outcome>(&mut self, call: impl FnOnce(u32) -> R) {
        match self.payload() {
            Ok((offset, _, _)) => call(offset).finish(self),
            Err(error) => self.set_error(error),
        }
    }

    /// Runs a handler that takes `io_Offset` and `io_Data` as `io_Length` bytes.
    pub fn read<R: Outcome>(&mut self, call: impl FnOnce(u32, &mut [u8]) -> R) {
        match self.payload() {
            // SAFETY: the requester lends io_Data for io_Length bytes until
            // the reply; the length fits in isize and the pointer is non-null.
            Ok((offset, data, length)) => call(offset, unsafe { core::slice::from_raw_parts_mut(data, length) }).finish(self),
            Err(error) => self.set_error(error),
        }
    }

    /// Runs a handler that takes `io_Offset` and `io_Data` as read-only bytes.
    pub fn write<R: Outcome>(&mut self, call: impl FnOnce(u32, &[u8]) -> R) {
        match self.payload() {
            // SAFETY: as in `read`.
            Ok((offset, data, length)) => call(offset, unsafe { core::slice::from_raw_parts(data, length) }).finish(self),
            Err(error) => self.set_error(error),
        }
    }
}

/// One open unit. `io_Unit` points at `unit`; the unit task's stack follows.
#[repr(C)]
struct UnitBlock<U> {
    unit: t::Unit,
    task: t::Task,
    next: *mut UnitBlock<U>,
    number: u32,
    bytes: u32,
    allocation: t::APTR,
    /// Request a handler is running, by the unit task or a quick `BeginIO`.
    current: *mut t::IORequest,
    stopped: bool,
    /// Set by the last close: the unit task ends after its current request.
    closing: bool,
    /// Set by the unit task, under the `Forbid` it ends in.
    ended: bool,
    /// Task waiting in the last close for the unit task to end, or null.
    closer: *mut t::Task,
    state: U,
}

/// Tells `device-llvm.s` that the runtime set `io_Error` and replied itself.
const HANDLED: i32 = 0x10000;

fn new_list(list: *mut t::List, kind: u32) {
    // SAFETY: callers pass a list inside memory they own.
    unsafe {
        (*list).lh_Head = (&raw mut (*list).lh_Tail).cast();
        (*list).lh_Tail = null_mut();
        (*list).lh_TailPred = list.cast();
        (*list).lh_Type = kind as u8;
    }
}

unsafe fn port<U>(block: *mut UnitBlock<U>) -> *mut t::MsgPort {
    unsafe { &raw mut (*block).unit.unit_MsgPort }
}

/// Wakes the unit task if queued requests can run. Call inside `Disable`.
unsafe fn wake<U>(block: *mut UnitBlock<U>) {
    unsafe {
        let port = port(block);
        let list = &raw mut (*port).mp_MsgList;
        if !(*block).stopped && (*list).lh_TailPred != list.cast() && (*port).mp_Flags == t::PA_SIGNAL as u8 {
            exec::Signal(exec_base(), (*port).mp_SigTask.cast(), 1 << (*port).mp_SigBit);
        }
    }
}

/// Replies every queued request with `IOERR_ABORTED`, one per `Disable`.
unsafe fn flush<U>(block: *mut UnitBlock<U>) {
    loop {
        unsafe {
            exec::Disable(exec_base());
            let request = exec::GetMsg(exec_base(), port(block)).cast::<t::IORequest>();
            if !request.is_null() {
                (*request).io_Error = t::IOERR_ABORTED as i8;
                exec::ReplyMsg(exec_base(), request.cast());
            }
            exec::Enable(exec_base());
            if request.is_null() {
                return;
            }
        }
    }
}

/// Runs the handler of one request; a panic in it ends the request with
/// `IOERR_ABORTED`.
unsafe fn run<D: DeviceDefinition>(block: *mut UnitBlock<D::Unit>, io: *mut t::IORequest, worker: bool) {
    // SAFETY: the caller made `io` the unit's current request, which gives
    // it the unit's state until it clears `current`.
    let state = unsafe { &mut (*block).state };
    let mut held = HeldSdBus::default();
    let mut request = Request { io, worker_bus: worker.then_some(&mut held) };
    if catch(|| D::run(state, &mut request)).is_none() {
        // SAFETY: the request is still the device's until it is replied.
        unsafe { (*io).io_Error = t::IOERR_ABORTED as i8 };
    }
}

/// Opens unit `unit`, making its state and task on its first open.
pub fn device_open<D: DeviceDefinition>(device: DeviceHandle, request: RequestHandle, unit: u32, _flags: u32) -> i32
where D::Unit: Default {
    open_unit::<D>(device, request, unit, |out| { out.write(D::Unit::default()); true })
}

/// Open with a fallible constructor for a new unit. Existing units reuse their state.
pub fn device_open_with<D: DeviceDefinition>(device: DeviceHandle, request: RequestHandle, unit: u32,
                                             create: fn(u32) -> Option<D::Unit>) -> i32 {
    open_unit::<D>(device, request, unit, |out| match create(unit) {
        Some(state) => { out.write(state); true }
        None => false,
    })
}

fn open_unit<D: DeviceDefinition>(device: DeviceHandle, request: RequestHandle, unit: u32,
                                  init: impl FnOnce(&mut MaybeUninit<D::Unit>) -> bool) -> i32 {
    if unit >= D::UNITS || broken() {
        return t::IOERR_OPENFAIL;
    }
    // SAFETY: Exec calls Open under Forbid with its live base and request;
    // the unit list in `user_data` changes only under that Forbid.
    unsafe {
        if (*device.0).header.dd_Library.lib_OpenCnt == u16::MAX { return t::IOERR_UNITBUSY; }
        let mut block = (*device.0).user_data.cast::<UnitBlock<D::Unit>>();
        while !block.is_null() && (*block).number != unit {
            block = (*block).next;
        }
        if block.is_null() {
            block = start_unit::<D>(device.0, unit, init);
            if block.is_null() {
                return t::IOERR_OPENFAIL;
            }
        } else if D::EXCLUSIVE || (*block).unit.unit_OpenCnt == 0 {
            return t::IOERR_UNITBUSY;
        }
        (*block).unit.unit_OpenCnt += 1;
        (*request.0).io_Unit = block.cast();
    }
    0
}

/// Allocates a unit with its state, port, and task, and starts the task.
unsafe fn start_unit<D: DeviceDefinition>(device: *mut DeviceContext, number: u32,
    init: impl FnOnce(&mut MaybeUninit<D::Unit>) -> bool) -> *mut UnitBlock<D::Unit> {
    let header = size_of::<UnitBlock<D::Unit>>().next_multiple_of(4);
    let Some(stack) = D::STACK.checked_next_multiple_of(4) else { return null_mut(); };
    // AllocMem guarantees longword alignment; stronger Rust unit alignments need room to round up.
    let alignment = align_of::<UnitBlock<D::Unit>>();
    let padding = alignment.saturating_sub(4);
    let Some(bytes) = (header as u32).checked_add(stack).and_then(|n| n.checked_add(padding as u32))
        .filter(|n| *n <= isize::MAX as u32) else { return null_mut(); };
    unsafe {
        let allocation = exec::AllocMem(exec_base(), bytes, t::MEMF_PUBLIC | t::MEMF_CLEAR);
        if allocation.is_null() { return null_mut(); }
        let raw = allocation.cast::<u8>();
        let block = raw.add(raw.align_offset(alignment)).cast::<UnitBlock<D::Unit>>();
        (*block).allocation = allocation;
        let port = port(block);
        (*port).mp_Node.ln_Type = t::NT_MSGPORT as u8;
        (*port).mp_Flags = t::PA_IGNORE as u8;
        new_list(&raw mut (*port).mp_MsgList, t::NT_MESSAGE);
        (*block).number = number;
        (*block).bytes = bytes;
        // A constructor may yield. Reserve this unit and hold the resident until it returns.
        (*device).header.dd_Library.lib_OpenCnt += 1;
        (*block).next = (*device).user_data.cast();
        (*device).user_data = block.cast();
        let output = &mut *(&raw mut (*block).state).cast::<MaybeUninit<D::Unit>>();
        // Both constructors write only after the user function has returned successfully.
        if catch(|| init(output)) != Some(true) {
            unlink_unit(device, block);
            (*device).header.dd_Library.lib_OpenCnt -= 1;
            exec::FreeMem(exec_base(), allocation, bytes);
            return null_mut();
        }
        let task = &raw mut (*block).task;
        (*task).tc_Node.ln_Type = t::NT_TASK as u8;
        (*task).tc_Node.ln_Name = (*device).header.dd_Library.lib_Node.ln_Name;
        new_list(&raw mut (*task).tc_MemEntry, 0);
        let low = block.cast::<u8>().add(header);
        (*task).tc_SPLower = low.cast();
        (*task).tc_SPUpper = low.add(stack as usize).cast();
        (*task).tc_SPReg = (*task).tc_SPUpper;
        (*task).tc_UserData = block.cast();
        if broken() || exec::AddTask(exec_base(), task, unit_task::<D> as *const () as t::APTR, null_mut()).is_null() {
            catch(|| ptr::drop_in_place(&raw mut (*block).state));
            unlink_unit(device, block);
            (*device).header.dd_Library.lib_OpenCnt -= 1;
            exec::FreeMem(exec_base(), allocation, bytes);
            return null_mut();
        }
        (*device).header.dd_Library.lib_OpenCnt -= 1;
        block
    }
}

/// Unlink a known unit while Exec holds Forbid.
unsafe fn unlink_unit<U>(device: *mut DeviceContext, block: *mut UnitBlock<U>) {
    unsafe {
        let mut link = (&raw mut (*device).user_data).cast::<*mut UnitBlock<U>>();
        while *link != block {
            link = &raw mut (**link).next;
        }
        *link = (*block).next;
    }
}

/// Closes a request's unit; its last close ends the task and drops the state.
///
/// The last close tells the unit task to end and waits until it has: a
/// handler it is running finishes and its request is replied, and requests
/// still queued are replied with `IOERR_ABORTED`. A requester must finish its
/// I/O before `CloseDevice`, as for any Exec device. A handler that never
/// returns keeps the closing task waiting.
pub fn device_close<D: DeviceDefinition>(device: DeviceHandle, request: RequestHandle) {
    let exec = exec_base();
    // SAFETY: Exec calls Close under Forbid with a request this device opened.
    // Waiting breaks that Forbid, so the unit leaves the device's list first
    // and no other open finds it. The device stays loaded meanwhile, since
    // its open count drops only after Close returns.
    unsafe {
        let block = (*request.0).io_Unit.cast::<UnitBlock<D::Unit>>();
        if block.is_null() {
            return;
        }
        (*block).unit.unit_OpenCnt -= 1;
        if (*block).unit.unit_OpenCnt != 0 {
            return;
        }
        unlink_unit(device.0, block);
        exec::SetSignal(exec, 0, t::SIGF_SINGLE);
        exec::Disable(exec);
        (*block).closing = true;
        let running = !(*block).ended;
        if running {
            (*block).closer = exec::FindTask(exec, null());
            let port = port(block);
            // A task that has not run yet sees `closing` before it waits.
            if (*port).mp_Flags == t::PA_SIGNAL as u8 {
                exec::Signal(exec, (*port).mp_SigTask.cast(), 1 << (*port).mp_SigBit);
            }
        }
        exec::Enable(exec);
        if running {
            // The unit task signals as it ends, so a stray signal only loops.
            while !read_volatile(&raw const (*block).ended) {
                exec::Wait(exec, t::SIGF_SINGLE);
            }
            // Semaphores wait on this signal too, and expect it clear.
            exec::SetSignal(exec, 0, t::SIGF_SINGLE);
        }
        // The task has ended: Exec removed it under the Forbid it set
        // `ended` in, so nothing runs on its stack any more.
        flush(block);
        catch(|| ptr::drop_in_place(&raw mut (*block).state));
        exec::FreeMem(exec, (*block).allocation, (*block).bytes);
    }
}

/// Starts a request: runs built-in and idle quick commands at once, and
/// queues the rest for the unit task.
pub fn device_begin_io<D: DeviceDefinition>(request: RequestHandle) -> i32 {
    let io = request.0;
    // SAFETY: Exec passes a request opened on this device; its unit is live
    // until CloseDevice. Shared unit fields change only inside Disable.
    unsafe {
        let block = (*io).io_Unit.cast::<UnitBlock<D::Unit>>();
        (*io).io_Error = 0;
        let command = (*io).io_Command;
        let mode = match u32::from(command) {
            t::NSCMD_DEVICEQUERY => {
                device_query::<D>(io);
                None
            }
            t::CMD_STOP => {
                exec::Disable(exec_base());
                (*block).stopped = true;
                exec::Enable(exec_base());
                None
            }
            t::CMD_START => {
                exec::Disable(exec_base());
                (*block).stopped = false;
                wake(block);
                exec::Enable(exec_base());
                None
            }
            t::CMD_FLUSH => {
                flush(block);
                None
            }
            _ => {
                if u32::from(command) == t::CMD_RESET {
                    exec::Disable(exec_base());
                    (*block).stopped = false;
                    exec::Enable(exec_base());
                    flush(block);
                }
                let mode = D::mode(command);
                if mode.is_none() && u32::from(command) != t::CMD_RESET {
                    (*io).io_Error = t::IOERR_NOCMD as i8;
                }
                mode
            }
        };
        let quick_flag = t::IOF_QUICK as u8;
        let Some(quick) = mode else {
            if (*io).io_Flags & quick_flag == 0 {
                exec::ReplyMsg(exec_base(), io.cast());
            }
            return HANDLED;
        };
        exec::Disable(exec_base());
        let list = &raw mut (*port(block)).mp_MsgList;
        if broken() {
            // A broken device runs no more handlers. Checked inside this
            // Disable, so no request joins a queue its unit task has flushed.
            (*io).io_Error = t::IOERR_ABORTED as i8;
            if (*io).io_Flags & quick_flag == 0 {
                exec::ReplyMsg(exec_base(), io.cast());
            }
        } else if quick && (*block).current.is_null() && !(*block).stopped && (*list).lh_TailPred == list.cast() {
            (*block).current = io;
            exec::Enable(exec_base());
            run::<D>(block, io, false);
            exec::Disable(exec_base());
            (*block).current = null_mut();
            if (*io).io_Flags & quick_flag == 0 {
                exec::ReplyMsg(exec_base(), io.cast());
            }
            wake(block);
        } else {
            (*io).io_Flags &= !quick_flag;
            exec::PutMsg(exec_base(), port(block), io.cast());
        }
        exec::Enable(exec_base());
    }
    HANDLED
}

/// Aborts a request still waiting in its unit's queue with `IOERR_ABORTED`.
/// A request that is running or done is left alone.
pub fn device_abort_io<D: DeviceDefinition>(request: RequestHandle) -> i32 {
    let io = request.0;
    // SAFETY: inside Disable the queue holds still, and a request found in it
    // is waiting: the unit task takes a request and marks it current in one
    // Disable. The request is looked for rather than trusted by its node
    // type, which a request copied from a queued one also has.
    unsafe {
        let block = (*io).io_Unit.cast::<UnitBlock<D::Unit>>();
        exec::Disable(exec_base());
        let mut node = (*port(block)).mp_MsgList.lh_Head;
        while !(*node).ln_Succ.is_null() && node != io.cast() {
            node = (*node).ln_Succ;
        }
        if node == io.cast() {
            exec::Remove(exec_base(), node);
            (*io).io_Error = t::IOERR_ABORTED as i8;
            exec::ReplyMsg(exec_base(), io.cast());
        }
        exec::Enable(exec_base());
    }
    0
}

/// Fills a New Style Device query result.
unsafe fn device_query<D: DeviceDefinition>(io: *mut t::IORequest) {
    let size = size_of::<t::NSDeviceQueryResult>() as u32;
    let request = Request { io, worker_bus: None };
    unsafe {
        match request.standard() {
            Some(standard) if !(*standard).io_Data.is_null() && (*standard).io_Length >= size => {
                let result = (*standard).io_Data.cast::<t::NSDeviceQueryResult>();
                (*result).nsdqr_DevQueryFormat = 0;
                (*result).nsdqr_SizeAvailable = size;
                (*result).nsdqr_DeviceType = D::DEVICE_TYPE;
                (*result).nsdqr_DeviceSubType = 0;
                (*result).nsdqr_SupportedCommands = D::COMMANDS.as_ptr().cast_mut().cast();
                (*standard).io_Actual = size;
            }
            _ => (*io).io_Error = t::IOERR_BADLENGTH as i8,
        }
    }
}

/// Body of a unit task: runs queued requests in order and replies to each,
/// until the unit's last close or a panic in the device ends it.
extern "C" fn unit_task<D: DeviceDefinition>() {
    // SAFETY: `start_unit` put the unit in tc_UserData; the last close frees
    // the unit only once this task has ended.
    unsafe {
        let me = exec::FindTask(exec_base(), null());
        let block = (*me).tc_UserData.cast::<UnitBlock<D::Unit>>();
        // A new task has every user signal free; should none be, the unit
        // still wakes, on Ctrl-F, rather than waiting on no bit at all.
        let signal = match exec::AllocSignal(exec_base(), -1) {
            bit if bit >= 0 => bit as u8,
            _ => t::SIGBREAKB_CTRL_F as u8,
        };
        let port = port(block);
        exec::Disable(exec_base());
        (*port).mp_SigBit = signal;
        (*port).mp_SigTask = me.cast();
        (*port).mp_Flags = t::PA_SIGNAL as u8;
        exec::Enable(exec_base());
        'serve: loop {
            loop {
                exec::Disable(exec_base());
                if (*block).closing || broken() {
                    // Nothing signals this task once it stops listening.
                    (*port).mp_Flags = t::PA_IGNORE as u8;
                    exec::Enable(exec_base());
                    break 'serve;
                }
                // A quick BeginIO may be running a handler; it wakes us after.
                let io = if (*block).stopped || !(*block).current.is_null() {
                    null_mut()
                } else {
                    exec::GetMsg(exec_base(), port).cast::<t::IORequest>()
                };
                if io.is_null() {
                    exec::Enable(exec_base());
                    break;
                }
                (*block).current = io;
                exec::Enable(exec_base());
                run::<D>(block, io, true);
                exec::Disable(exec_base());
                exec::ReplyMsg(exec_base(), io.cast());
                (*block).current = null_mut();
                exec::Enable(exec_base());
            }
            exec::Wait(exec_base(), 1 << signal);
        }
        // Once the device is broken, queued requests are not run.
        flush(block);
        // Returning under Forbid ends this task in Exec's finalizer, which
        // removes it before any other task runs: the closer frees this
        // stack only after that.
        exec::Forbid(exec_base());
        (*block).ended = true;
        let closer = (*block).closer;
        if !closer.is_null() {
            exec::Signal(exec_base(), closer, t::SIGF_SINGLE);
        }
    }
}
