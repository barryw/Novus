// Reviewed methods of the exec.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 exec.doc Autodocs.

/// Memory from [`Library::AllocVec`], freed when dropped, or when the
/// program ends if it is forgotten (see [`crate::exit`]). Its contents are
/// whatever the system left there unless `MEMF_CLEAR` was asked for, so it is
/// reached through pointers, not as a slice.
pub struct Allocation<'a> {
    exec: core::marker::PhantomData<&'a Library>,
    memory: core::ptr::NonNull<u8>,
    size: usize,
    held: crate::exit::Tracked<HeldVec>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Allocation<'_> {
    fn drop(&mut self) {}
}

/// Memory to give back with `FreeVec`, listed by [`crate::exit`].
struct HeldVec {
    memory: *mut u8,
}

impl Drop for HeldVec {
    fn drop(&mut self) {
        // SAFETY: AllocVec returned this memory and nothing else frees it.
        unsafe { FreeVec(crate::exec_base(), self.memory.cast()) };
    }
}

impl Allocation<'_> {
    /// The first byte.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size }

    /// Always false: a zero-size allocation is never made.
    pub fn is_empty(&self) -> bool { false }

    /// Gives up the memory without freeing it; free it with the raw `FreeVec`.
    ///
    /// # Safety
    /// Something must free the memory: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<u8> {
        let (held, memory) = crate::exit::take!(self, held, memory);
        core::mem::forget(held.into_inner());
        memory
    }
}

/// Memory from [`Library::AllocMem`], freed with its size when dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]). Its
/// contents are whatever the system left there unless `MEMF_CLEAR` was asked
/// for, so it is reached through pointers, not as a slice.
pub struct Memory<'a> {
    exec: core::marker::PhantomData<&'a Library>,
    memory: core::ptr::NonNull<u8>,
    size: t::ULONG,
    held: crate::exit::Tracked<HeldMemory>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Memory<'_> {
    fn drop(&mut self) {}
}

/// Memory to give back with `FreeMem`, listed by [`crate::exit`].
struct HeldMemory {
    memory: *mut u8,
    size: t::ULONG,
}

impl Drop for HeldMemory {
    fn drop(&mut self) {
        // SAFETY: AllocMem returned this memory for this size and nothing else frees it.
        unsafe { FreeMem(crate::exec_base(), self.memory.cast(), self.size) };
    }
}

impl<'a> Memory<'a> {
    /// Takes over memory obtained elsewhere. With no memory to list it, the
    /// block is freed and the result is `None`.
    ///
    /// # Safety
    /// `memory` must be a block that `AllocMem` returned for `size` bytes and
    /// that nothing else frees.
    #[inline]
    pub unsafe fn from_raw(exec: &'a Library, memory: core::ptr::NonNull<u8>, size: t::ULONG) -> Option<Self> {
        // SAFETY: the value borrows `exec`; an unlisted state frees the block when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldMemory { memory: memory.as_ptr(), size }, exec.parent()) }.ok()?;
        Some(Self { exec: core::marker::PhantomData, memory, size, held })
    }

    /// The first byte. The block is longword aligned.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size as usize }

    /// True for a block of no bytes, which [`Library::AllocMem`] never makes.
    pub fn is_empty(&self) -> bool { self.size == 0 }

    /// Gives up the memory without freeing it; free it with the raw `FreeMem`
    /// and [`Memory::len`].
    ///
    /// # Safety
    /// Something must free the memory: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<u8> {
        let (held, memory) = crate::exit::take!(self, held, memory);
        core::mem::forget(held.into_inner());
        memory
    }
}

/// A memory pool from [`Library::CreatePool`], deleted with everything still
/// allocated in it when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]). It cannot leave the task that created
/// it, which is the one task the pool vectors allow to use a pool.
pub struct Pool<'a> {
    exec: &'a Library,
    header: core::ptr::NonNull<core::ffi::c_void>,
    held: crate::exit::Tracked<HeldPool>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Pool<'_> {
    fn drop(&mut self) {}
}

/// A pool to delete, listed by [`crate::exit`].
struct HeldPool {
    header: *mut core::ffi::c_void,
}

impl Drop for HeldPool {
    fn drop(&mut self) {
        // SAFETY: CreatePool returned this header and nothing else deletes it;
        // every `Pooled` borrowed from it is gone, and at exit no other task
        // runs that could use it.
        unsafe { DeletePool(crate::exec_base(), self.header) };
    }
}

impl<'a> Pool<'a> {
    /// Takes over a pool obtained elsewhere. With no memory to list it, the
    /// pool is deleted and the result is `None`.
    ///
    /// # Safety
    /// `header` must be a pool that `CreatePool` returned, that nothing else
    /// deletes, and that no other task uses.
    pub unsafe fn from_raw(exec: &'a Library, header: core::ptr::NonNull<core::ffi::c_void>) -> Option<Self> {
        // SAFETY: the value borrows `exec`; an unlisted state deletes the pool when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldPool { header: header.as_ptr() }, exec.parent()) }.ok()?;
        Some(Self { exec, header, held })
    }

    /// The pool header, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.header }

    /// Gives up the pool without deleting it.
    ///
    /// # Safety
    /// Something must delete the pool: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let (held, header) = crate::exit::take!(self, held, header);
        core::mem::forget(held.into_inner());
        header
    }
}

/// Memory from [`Library::AllocPooled`], returned to its pool when dropped.
/// The pool cannot be deleted while it exists. It is not listed by
/// [`crate::exit`]: forgotten, it goes with its pool, which is.
pub struct Pooled<'p> {
    pool: &'p Pool<'p>,
    memory: core::ptr::NonNull<u8>,
    size: t::ULONG,
}

impl<'p> Pooled<'p> {
    /// Wraps pooled memory obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `memory` must be a block that `AllocPooled` returned from `pool` for
    /// `size` bytes and that nothing else frees.
    pub unsafe fn from_raw(pool: &'p Pool<'_>, memory: core::ptr::NonNull<u8>, size: t::ULONG) -> Self {
        Self { pool, memory, size }
    }

    /// The first byte. The block is longword aligned.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size as usize }

    /// True for a block of no bytes, which [`Library::AllocPooled`] never makes.
    pub fn is_empty(&self) -> bool { self.size == 0 }

    /// Gives up the memory without freeing it. It stays allocated until the
    /// pool is deleted, or the raw `FreePooled` is given it and
    /// [`Pooled::len`].
    pub fn into_raw(self) -> core::ptr::NonNull<u8> {
        let memory = self.memory;
        core::mem::forget(self);
        memory
    }
}

impl Drop for Pooled<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocPooled returned this memory from this pool for this
        // size, which is not zero, and nothing else frees it.
        unsafe { FreePooled(self.pool.exec.as_raw(), self.pool.header.as_ptr(), self.memory.as_ptr().cast(), self.size) };
    }
}

/// A signal bit of the calling task from [`Library::AllocSignal`], freed when
/// dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]). It cannot leave the task that allocated it.
pub struct SignalBit<'a> {
    exec: core::marker::PhantomData<&'a Library>,
    number: u8,
    held: crate::exit::Tracked<HeldSignal>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for SignalBit<'_> {
    fn drop(&mut self) {}
}

/// A signal to free, listed by [`crate::exit`], with the task it is of.
struct HeldSignal {
    task: *mut t::Task,
    number: u8,
}

impl Drop for HeldSignal {
    fn drop(&mut self) {
        let exec = crate::exec_base();
        // SAFETY: a signal is freed only by the task it is allocated in. At
        // exit a signal of a thread that has ended went with its task, and
        // there is nothing to free.
        unsafe {
            if FindTask(exec, core::ptr::null()) == self.task {
                FreeSignal(exec, self.number as t::BYTE);
            }
        }
    }
}

impl<'a> SignalBit<'a> {
    /// Takes over a signal bit obtained elsewhere. With no memory to list it,
    /// the signal is freed and the result is `None`.
    ///
    /// # Safety
    /// `number` must be a signal that `AllocSignal` returned in the calling
    /// task and that nothing else frees.
    pub unsafe fn from_raw(exec: &'a Library, number: u8) -> Option<Self> {
        // SAFETY: FindTask(NULL) reads the calling task.
        let task = unsafe { FindTask(exec.as_raw(), core::ptr::null()) };
        // SAFETY: the value borrows `exec`; an unlisted state frees the signal when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldSignal { task, number }, exec.parent()) }.ok()?;
        Some(Self { exec: core::marker::PhantomData, number, held })
    }

    /// The signal's bit number, 0 to 31.
    pub fn number(&self) -> u8 { self.number }

    /// The signal as a mask, for [`Library::Wait`] and [`Library::SetSignal`].
    pub fn mask(&self) -> t::ULONG { 1 << (self.number & 31) }

    /// Gives up the signal without freeing it, and returns its number.
    ///
    /// # Safety
    /// Something must free the signal: nothing does at exit.
    pub unsafe fn into_raw(self) -> u8 {
        let (held, number) = crate::exit::take!(self, held, number);
        core::mem::forget(held.into_inner());
        number
    }
}

/// Task switching forbidden by [`Library::Forbid`], permitted again when
/// dropped.
pub struct Forbidden<'a> {
    exec: &'a Library,
}

impl Drop for Forbidden<'_> {
    fn drop(&mut self) {
        // SAFETY: this task called Forbid once for this value.
        unsafe { Permit(self.exec.as_raw()) };
    }
}

/// Interrupts disabled by [`Library::Disable`], enabled again when dropped.
pub struct Disabled<'a> {
    exec: &'a Library,
}

impl Drop for Disabled<'_> {
    fn drop(&mut self) {
        // SAFETY: this task called Disable once for this value.
        unsafe { Enable(self.exec.as_raw()) };
    }
}

/// A message port from [`Library::CreateMsgPort`], deleted when dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]). It
/// signals the task that created it, and cannot leave that task.
///
/// A port that something else owns, such as a window's, can be borrowed
/// with [`MsgPort::borrowed`].
pub struct MsgPort<'a> {
    exec: &'a Library,
    port: core::ptr::NonNull<t::MsgPort>,
    /// The port while this value owns it; none when it is borrowed.
    held: Option<crate::exit::Tracked<HeldPort>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for MsgPort<'_> {
    fn drop(&mut self) {}
}

/// A port to delete, listed by [`crate::exit`].
struct HeldPort {
    port: *mut t::MsgPort,
}

impl Drop for HeldPort {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: CreateMsgPort made the port, which is this value's own.
        unsafe { delete_port(self.port) };
    }
}

/// Deletes a port `CreateMsgPort` made, from any task. Deleting a port frees
/// its signal in the calling task; when the port signals another task, as
/// at exit for one a thread made, the calling task's own allocation of that
/// bit is put back as it was.
///
/// # Safety
/// `CreateMsgPort` must have made the port, and nothing may use it after.
#[inline]
pub unsafe fn delete_port(port: *mut t::MsgPort) {
    let exec = crate::exec_base();
    // SAFETY: as the caller promises. ThisTask is what FindTask(NULL)
    // returns, and readable (exec/execbase.h); here it saves a call.
    unsafe {
        if (*port).mp_SigTask == (*exec).ThisTask.cast() {
            DeleteMsgPort(exec, port);
        } else {
            delete_foreign_port(exec, port);
        }
    }
}

/// [`delete_port`] for a port that signals another task.
#[cold]
#[inline(never)]
unsafe fn delete_foreign_port(exec: Base, port: *mut t::MsgPort) {
    // SAFETY: as for `delete_port`; the calling task's fields are its own.
    unsafe {
        let me = (*exec).ThisTask;
        Forbid(exec);
        let bit = 1u32.checked_shl((*port).mp_SigBit.into()).unwrap_or(0);
        let had = (*me).tc_SigAlloc & bit;
        DeleteMsgPort(exec, port);
        (*me).tc_SigAlloc |= had;
        Permit(exec);
    }
}

/// Makes a port that signals another task signal the calling one, so that
/// it can be waited on here, as at exit for one a thread made. False when
/// the calling task has no free signal.
///
/// # Safety
/// The port must be a valid `PA_SIGNAL` port that no other task waits on.
pub unsafe fn adopt_port(port: *mut t::MsgPort) -> bool {
    let exec = crate::exec_base();
    // SAFETY: as the caller promises; the port's fields change under Forbid.
    unsafe {
        let me = FindTask(exec, core::ptr::null());
        if (*port).mp_SigTask == me.cast() {
            return true;
        }
        let bit = AllocSignal(exec, -1);
        if bit < 0 {
            return false;
        }
        Forbid(exec);
        (*port).mp_SigTask = me.cast();
        (*port).mp_SigBit = bit as t::UBYTE;
        Permit(exec);
        true
    }
}

impl<'a> MsgPort<'a> {
    /// Takes over a port made in the calling task.
    #[inline]
    fn own(exec: &'a Library, port: core::ptr::NonNull<t::MsgPort>) -> Option<Self> {
        // SAFETY: the value borrows `exec`, so it cannot outlive the handle's open.
        match unsafe { crate::exit::Tracked::with_parent(HeldPort { port: port.as_ptr() }, exec.parent()) } {
            Ok(held) => Some(Self { exec, port, held: Some(held) }),
            Err(_) => None,
        }
    }

    /// Takes over a message port obtained elsewhere. With no memory to list
    /// it the port is deleted and the result is `None`.
    ///
    /// # Safety
    /// `port` must be an initialized message port whose arrival action is
    /// `PA_SIGNAL` and whose `mp_SigTask` is the calling task. `CreateMsgPort`
    /// must have made it, nothing else may delete it, and every message sent
    /// to it must have been replied before the value is dropped.
    pub unsafe fn from_raw(exec: &'a Library, port: core::ptr::NonNull<t::MsgPort>) -> Option<Self> { Self::own(exec, port) }

    /// Borrows a port something else owns, such as a window's; dropping the
    /// result leaves it as it is.
    ///
    /// # Safety
    /// `port` must be an initialized message port that stays valid while the
    /// result is used, whose arrival action is `PA_SIGNAL` and whose
    /// `mp_SigTask` is the calling task.
    pub unsafe fn borrowed(exec: &'a Library, port: core::ptr::NonNull<t::MsgPort>) -> Self { Self { exec, port, held: None } }

    /// The port, for raw vector calls. Whoever sends a message to it must see
    /// that it is replied before the port is deleted.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::MsgPort> { self.port }

    /// What a request made to reply to this port is listed as made from: the
    /// port when this value owns it, else the library handle.
    fn parent(&self) -> crate::exit::Parent<'_> {
        match &self.held {
            Some(held) => held.parent(),
            None => self.exec.parent(),
        }
    }

    /// The port's signal as a mask, for [`Library::Wait`].
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the port is valid while this value exists.
        1u32.checked_shl(unsafe { (*self.port.as_ptr()).mp_SigBit }.into()).unwrap_or(0)
    }

    /// The exec.library handle the port borrows: what an owner that takes
    /// the port over is listed as made from.
    pub(crate) fn library(&self) -> &'a Library { self.exec }

    /// Gives up the port without deleting it.
    ///
    /// # Safety
    /// Something must delete the port: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::MsgPort> {
        let (held, port) = crate::exit::take!(self, held, port);
        if let Some(held) = held {
            core::mem::forget(held.into_inner());
        }
        port
    }
}

/// An NDK I/O request structure: `IORequest`, or a device's own that begins
/// with one, such as `IOStdReq` and `timerequest`.
///
/// # Safety
/// The type must be `#[repr(C)]`, begin with a `t::IORequest`, and be plain
/// data of the NDK that the device it is used with takes as its request.
pub unsafe trait Request: Copy {}

// SAFETY: the NDK's request structures, each beginning with an IORequest.
unsafe impl Request for t::IORequest {}
// SAFETY: as above.
unsafe impl Request for t::IOStdReq {}
// SAFETY: as above.
unsafe impl Request for t::timerequest {}

/// A unit of a device whose requests and commands are known well enough to
/// start them without `unsafe`: what [`Library::OpenDevice`] opens. A value
/// names the device, the unit number and the flags of `OpenDevice`;
/// [`crate::timer::Unit`] is one.
///
/// # Safety
/// An implementation promises all of this:
/// - [`Unit::NAME`] is a device's own name in its own letter case, and the
///   device takes requests of [`Unit::Request`]. [`Unit::ROM`] is true only
///   for a device that is in the ROM of every Kickstart from V37 on, so that
///   opening it never loads a file.
/// - Every value's [`Unit::number`] and [`Unit::flags`] may be given to
///   `OpenDevice` for that device: the open may fail but does no harm.
/// - [`Unit::prepare`] writes nothing but `io_Command` and the fields after
///   the `IORequest` that begins the request, sets every field the command
///   reads, and returns true only when the request then holds a command that
///   is sound to start with `DoIO` and with `SendIO` whatever the value was:
///   one that names no memory outside the request and harms no other
///   program.
/// - Every such command completes on its own or when `AbortIO` is called
///   for it: a request in progress is aborted and waited for when its guard
///   is dropped.
pub unsafe trait Unit: Copy {
    /// The request structure of the device.
    type Request: Request;
    /// A command with its arguments, as [`Library::DoIO`] and
    /// [`Library::SendIO`] take it.
    type Command;
    /// The device's name, as `OpenDevice` wants it.
    const NAME: &'static core::ffi::CStr;
    /// True for a device in the ROM; any other is only opened by a process.
    const ROM: bool;
    /// The unit number for `OpenDevice`.
    fn number(self) -> t::ULONG;
    /// The flags for `OpenDevice`.
    fn flags(self) -> t::ULONG { 0 }
    /// Writes `command` into an idle request opened on this unit. False if
    /// this unit does not take the command with these values.
    fn prepare(self, command: Self::Command, request: &mut Self::Request) -> bool;
}

/// An I/O request from [`Library::CreateIORequest`], deleted when dropped,
/// or when the program ends if it is forgotten (see [`crate::exit`]), and
/// its reply port after it. It is opened on no device: give it to
/// [`Library::OpenDevice`]. It cannot leave the task that created its port.
///
/// The request owns its reply port, so nothing else can take a reply off
/// the port or delete the port under a request the device still has.
/// Several requests that share one port are left to the raw vectors.
pub struct IORequest<'a, R: Request> {
    request: core::ptr::NonNull<R>,
    // Dropped first: it deletes the request, which replies to the port.
    held: crate::exit::Tracked<HeldRequest>,
    // Dropped after the request that replies to it.
    port: MsgPort<'a>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl<R: Request> Drop for IORequest<'_, R> {
    fn drop(&mut self) {}
}

/// A request to delete, listed by [`crate::exit`] as made from its reply
/// port, with whether it is open on a device and in progress there.
struct HeldRequest {
    request: *mut t::IORequest,
    open: bool,
    in_progress: bool,
}

impl HeldRequest {
    /// Aborts a command in progress and takes the request back, then closes
    /// the device it is open on.
    ///
    /// # Safety
    /// `open` and `in_progress` must say how the request is.
    unsafe fn close(&mut self) {
        let (exec, io) = (crate::exec_base(), self.request);
        // SAFETY: the request is open on its device. One in progress was
        // started and not taken back: the device completes it, at the latest
        // when asked to abort, and WaitIO takes it off the port. Then nothing
        // is outstanding, and the device is closed once.
        unsafe {
            if core::mem::take(&mut self.in_progress) {
                AbortIO(exec, io);
                // WaitIO waits for the port's signal in the calling task. At
                // exit that is the main task, which may not be the one the
                // port signals: the port is made to signal it. With no signal
                // free for that, the abort is waited out by asking.
                if !adopt_port((*io).io_Message.mn_ReplyPort) {
                    while CheckIO(exec, io).is_null() {}
                }
                WaitIO(exec, io);
            }
            if core::mem::take(&mut self.open) {
                CloseDevice(exec, io);
            }
        }
    }
}

impl Drop for HeldRequest {
    fn drop(&mut self) {
        // SAFETY: CreateIORequest made the request, which is this value's
        // own, and the fields say how it is. Its port is deleted after it.
        unsafe {
            self.close();
            DeleteIORequest(crate::exec_base(), self.request.cast());
        }
    }
}

impl<'a, R: Request> IORequest<'a, R> {
    /// Lists a request just made to reply to `port`. With no memory for
    /// that, the request is deleted and the port dropped.
    fn own(port: MsgPort<'a>, request: core::ptr::NonNull<R>) -> Option<Self> {
        let state = HeldRequest { request: request.as_ptr().cast(), open: false, in_progress: false };
        // SAFETY: the value owns `port` and drops it after the request; an
        // unlisted state deletes the request when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, port.parent()) }.ok()?;
        Some(Self { request, held, port })
    }

    /// Wraps a request obtained elsewhere, which this value then owns
    /// together with its reply port.
    ///
    /// # Safety
    /// `CreateIORequest` must have returned `request`, for at least the
    /// size of `R`. It must be open on no device, not in progress, and
    /// deleted by nothing else. Its `mn_ReplyPort` must be a port that
    /// `CreateMsgPort` made in the calling task, that nothing else deletes,
    /// that holds no message, and that nothing else is sent or replied to.
    ///
    /// With no memory to list the port and the request, both are deleted and
    /// the result is `None`.
    pub unsafe fn from_raw(exec: &'a Library, request: core::ptr::NonNull<R>) -> Option<Self> {
        // SAFETY: the caller vouches for the request and for its reply port, which is not NULL.
        let reply = unsafe { core::ptr::NonNull::new_unchecked((*request.as_ptr().cast::<t::IORequest>()).io_Message.mn_ReplyPort) };
        let (Some(port_node), Some(request_node)) = (crate::exit::Reserved::<HeldPort>::new(), crate::exit::Reserved::<HeldRequest>::new()) else {
            // SAFETY: both are the caller's to delete, the request first.
            unsafe {
                DeleteIORequest(exec.as_raw(), request.as_ptr().cast());
                DeleteMsgPort(exec.as_raw(), reply.as_ptr());
            }
            return None;
        };
        // SAFETY: the port borrows `exec`.
        let port = MsgPort { exec, port: reply, held: Some(unsafe { port_node.list(HeldPort { port: reply.as_ptr() }, exec.parent()) }) };
        let state = HeldRequest { request: request.as_ptr().cast(), open: false, in_progress: false };
        // SAFETY: the value owns the port and drops it after the request.
        let held = unsafe { request_node.list(state, port.parent()) };
        Some(Self { request, held, port })
    }

    /// The request, for raw vector calls. It is the system's memory: what
    /// is written to it must leave it a request this guard can delete.
    pub fn as_raw(&self) -> core::ptr::NonNull<R> { self.request }

    /// The signal of the request's reply port as a mask, for
    /// [`Library::Wait`].
    pub fn signal_mask(&self) -> t::ULONG { self.port.signal_mask() }

    /// Gives up the request and its reply port, which is its
    /// `mn_ReplyPort`, without deleting either.
    ///
    /// # Safety
    /// Something must delete both: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<R> {
        let (request, held, port) = crate::exit::take!(self, request, held, port);
        core::mem::forget(held.into_inner());
        // SAFETY: as the caller promises.
        unsafe { port.into_raw() };
        request
    }

    fn io(&self) -> *mut t::IORequest { self.request.as_ptr().cast() }
}

/// A request open on a device, from [`Library::OpenDevice`]: what
/// [`Library::DoIO`], [`Library::SendIO`], [`Library::CheckIO`],
/// [`Library::WaitIO`] and [`Library::AbortIO`] work on. When dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]), a command
/// still in progress is aborted and waited for, the device is closed, and
/// the request and its reply port are deleted, in that order. It cannot
/// leave the task that created its port.
///
/// The guard knows whether the request is in progress: from a successful
/// [`Library::SendIO`] until [`Library::WaitIO`] has taken it back. Until
/// then the device owns the request, and nothing starts, reads or frees it.
pub struct DeviceRequest<'a, U: Unit> {
    request: IORequest<'a, U::Request>,
    unit: U,
}

impl<'a, U: Unit> DeviceRequest<'a, U> {
    /// Wraps a request that is open on a device.
    ///
    /// # Safety
    /// A successful `OpenDevice` on the device, unit number and flags of
    /// `unit` must have opened `request`, nothing else may close it, and it
    /// must not be in progress.
    pub unsafe fn from_raw(mut request: IORequest<'a, U::Request>, unit: U) -> Self {
        request.held.open = true;
        Self { request, unit }
    }

    /// The request, for raw vector calls. While it is in progress it is the
    /// device's; and it must be left as this guard knows it: open, and in
    /// progress or not as [`DeviceRequest::in_progress`] says.
    pub fn as_raw(&self) -> core::ptr::NonNull<U::Request> { self.request.request }

    /// The unit the request was opened on.
    pub fn unit(&self) -> U { self.unit }

    /// The signal of the request's reply port as a mask, for
    /// [`Library::Wait`]: it arrives when a request started with
    /// [`Library::SendIO`] has completed.
    pub fn signal_mask(&self) -> t::ULONG { self.request.signal_mask() }

    /// True from a successful [`Library::SendIO`] until
    /// [`Library::WaitIO`] has taken the request back.
    pub fn in_progress(&self) -> bool { self.request.held.in_progress }

    /// A copy of the request as the device left it, for the results of the
    /// last command. `None` while the request is in progress, when its
    /// contents are the device's to change.
    pub fn read(&self) -> Option<U::Request> {
        // SAFETY: the request is valid while the guard exists, and nothing writes to it while it is idle.
        (!self.in_progress()).then(|| unsafe { self.request.request.as_ptr().read() })
    }

    /// Gives up the request without closing or deleting anything: it stays
    /// open on its device, and in progress if it was.
    ///
    /// # Safety
    /// Something must close the device and delete request and port: nothing
    /// does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<U::Request> {
        // SAFETY: as the caller promises.
        unsafe { self.request.into_raw() }
    }

    /// Writes `command` into the request and marks it active. False, with
    /// nothing started, while it is in progress or if the unit refuses.
    fn start(&mut self, command: U::Command) -> bool {
        if self.in_progress() {
            return false;
        }
        // SAFETY: the request is valid and idle, so nothing else reads or
        // writes it; the unit writes only its command.
        unsafe {
            if !self.unit.prepare(command, &mut *self.request.request.as_ptr()) {
                return false;
            }
            // "It is illegal to start IO using ... a request with type
            // NT_REPLYMSG", which is what a completed one has: "Active
            // requests have type NT_MESSAGE."
            (*self.request.io()).io_Message.mn_Node.ln_Type = t::NT_MESSAGE as u8;
        }
        true
    }
}

impl Library {
    /// The requirements to pass on for `size` bytes, or `None` for a size
    /// that is zero or that the allocator's rounding would wrap around.
    fn request(&self, size: t::ULONG, requirements: t::ULONG) -> Option<t::ULONG> {
        // `MEMF_REVERSE` "has a bug in pre-V39 systems", which the Autodoc
        // does not describe. It is an option, not a requirement: left out.
        let reverse = if self.version() < 39 { t::MEMF_REVERSE } else { 0 };
        (size != 0 && size <= i32::MAX as t::ULONG).then_some(requirements & !reverse)
    }

    /// Allocates memory (`AllocVec`) with `MEMF_` requirements. `None` when
    /// there is not enough, or for a size of zero or above 2 GB.
    /// `MEMF_REVERSE` is left out before V39, where it has a defect.
    ///
    /// ```no_run
    /// use amiga_sys::types::{MEMF_CHIP, MEMF_CLEAR};
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let plane = exec.AllocVec(320 / 8 * 200, MEMF_CHIP | MEMF_CLEAR).ok_or("no chip memory")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocVec(&self, size: t::ULONG, requirements: t::ULONG) -> Option<Allocation<'_>> {
        let requirements = self.request(size, requirements)?;
        // SAFETY: AllocVec accepts any size it can round and these requirements.
        let memory = core::ptr::NonNull::new(unsafe { AllocVec(self.as_raw(), size, requirements) })?;
        // SAFETY: the value borrows `self`; an unlisted state frees the memory when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldVec { memory: memory.as_ptr().cast() }, self.parent()) }.ok()?;
        Some(Allocation { exec: core::marker::PhantomData, memory: memory.cast(), size: size as usize, held })
    }

    /// Frees memory (`FreeVec`), as dropping it does.
    pub fn FreeVec(&self, allocation: Allocation<'_>) {
        drop(allocation);
    }

    /// Finds a task by name, or the calling task for `None` (`FindTask`).
    /// A task found by name can end at any time: use the result under
    /// `Forbid`.
    pub fn FindTask<'a>(&self, name: impl Into<Option<&'a core::ffi::CStr>>) -> Option<core::ptr::NonNull<t::Task>> {
        let name = name.into().map_or(core::ptr::null(), |name| name.as_ptr().cast());
        // SAFETY: the name is NUL-terminated or NULL.
        core::ptr::NonNull::new(unsafe { FindTask(self.as_raw(), name) })
    }

    /// Waits until one of the signals in `signals` arrives and returns those
    /// that did (`Wait`). With no signals it would never return, so it
    /// returns zero at once.
    pub fn Wait(&self, signals: t::ULONG) -> t::ULONG {
        if signals == 0 {
            return 0;
        }
        // SAFETY: Wait takes any signal mask.
        unsafe { Wait(self.as_raw(), signals) }
    }

    /// Sets the calling task's signals selected by `mask` to `new` and
    /// returns the previous state (`SetSignal`). `SetSignal(0, 0)` reads them.
    /// Any signal can be read and cleared. Setting is limited to the break
    /// signals `SIGBREAKF_CTRL_C` to `SIGBREAKF_CTRL_F` (bits 12 to 15) and
    /// bits 16 to 31, which the task allocates: bits 0 to 11 belong to the
    /// system (`SIGF_SINGLE`, `SIGF_BLIT`, `SIGF_DOS`, ...), and one that
    /// `new` and `mask` would set is left as it was. The raw vector sets any.
    pub fn SetSignal(&self, new: t::ULONG, mask: t::ULONG) -> t::ULONG {
        /// The signals a task may raise for itself.
        const SETTABLE: t::ULONG = !0xfff;
        // SAFETY: SetSignal takes any values, only changes the caller's signals, and is given none of the system's to set.
        unsafe { SetSignal(self.as_raw(), new, mask & (SETTABLE | !new)) }
    }

    /// Allocates memory (`AllocMem`) with `MEMF_` requirements. `None` when
    /// there is not enough, or for a size of zero or above 2 GB.
    /// `MEMF_REVERSE` is left out before V39, where it has a defect. The
    /// memory is freed when the result is dropped.
    ///
    /// ```no_run
    /// use amiga_sys::types::{MEMF_CLEAR, MEMF_PUBLIC};
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let block = exec.AllocMem(1024, MEMF_PUBLIC | MEMF_CLEAR).ok_or("no memory")?;
    /// assert_eq!(block.len(), 1024);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    #[inline]
    pub fn AllocMem(&self, size: t::ULONG, requirements: t::ULONG) -> Option<Memory<'_>> {
        let requirements = self.request(size, requirements)?;
        // SAFETY: AllocMem accepts any size it can round and these requirements.
        let memory = core::ptr::NonNull::new(unsafe { AllocMem(self.as_raw(), size, requirements) })?;
        // SAFETY: AllocMem returned the block for this size, and nothing else has it.
        unsafe { Memory::from_raw(self, memory.cast(), size) }
    }

    /// Frees memory (`FreeMem`), as dropping it does.
    pub fn FreeMem(&self, memory: Memory<'_>) {
        drop(memory);
    }

    /// The `MEMF_` attributes of the memory at `address` (`TypeOfMem`), or
    /// zero if it is not RAM the system manages. Any address may be asked
    /// about; it is not read.
    pub fn TypeOfMem<T>(&self, address: *const T) -> t::ULONG {
        // SAFETY: TypeOfMem compares the address with the memory lists only.
        unsafe { TypeOfMem(self.as_raw(), address.cast()) }
    }

    /// Copies bytes from `source` to the start of `dest` (`CopyMem`): as many
    /// as the shorter of the two holds. Returns how many were copied.
    pub fn CopyMem(&self, source: &[u8], dest: &mut [u8]) -> usize {
        let size = source.len().min(dest.len());
        // SAFETY: both slices hold `size` bytes, and a shared and a mutable
        // slice cannot overlap.
        unsafe { CopyMem(self.as_raw(), source.as_ptr().cast(), dest.as_mut_ptr().cast(), size as t::ULONG) };
        size
    }

    /// Copies longwords from `source` to the start of `dest`
    /// (`CopyMemQuick`): as many as the shorter of the two holds. Returns how
    /// many were copied. A slice that does not start on a longword boundary,
    /// which `CopyMemQuick` requires, is copied with `CopyMem`.
    pub fn CopyMemQuick(&self, source: &[u32], dest: &mut [u32]) -> usize {
        let count = source.len().min(dest.len());
        let (from, to, size) = (source.as_ptr(), dest.as_mut_ptr(), (count * 4) as t::ULONG);
        // SAFETY: both slices hold `size` bytes, a shared and a mutable slice
        // cannot overlap, and CopyMemQuick is given longword-aligned pointers
        // and a multiple of four bytes.
        unsafe {
            if from as usize % 4 == 0 && to as usize % 4 == 0 {
                CopyMemQuick(self.as_raw(), from.cast(), to.cast(), size);
            } else {
                CopyMem(self.as_raw(), from.cast(), to.cast(), size);
            }
        }
        count
    }

    /// Creates a memory pool (`CreatePool`) whose allocations have the `MEMF_`
    /// `requirements`, grows in puddles of `puddleSize` bytes, and gives each
    /// allocation above `threshSize` bytes a puddle of its own. `None` when
    /// there is no memory, before exec V39 (which has no pools), when
    /// `threshSize` is above `puddleSize`, or when `puddleSize` is above 2 GB.
    /// The pool and all memory in it are freed when the result is dropped.
    ///
    /// ```no_run
    /// use amiga_sys::types::MEMF_ANY;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let pool = exec.CreatePool(MEMF_ANY, 4096, 1024).ok_or("no pool")?;
    /// let node = exec.AllocPooled(&pool, 24).ok_or("no memory")?;
    /// exec.FreePooled(node);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreatePool(&self, requirements: t::ULONG, puddleSize: t::ULONG, threshSize: t::ULONG) -> Option<Pool<'_>> {
        if self.version() < 39 || threshSize > puddleSize || puddleSize > i32::MAX as t::ULONG {
            return None;
        }
        // SAFETY: exec is V39 or later and the sizes are ones CreatePool accepts.
        let header = core::ptr::NonNull::new(unsafe { CreatePool(self.as_raw(), requirements, puddleSize, threshSize) })?;
        // SAFETY: CreatePool returned the pool in this task, and nothing else has it.
        unsafe { Pool::from_raw(self, header) }
    }

    /// Deletes a pool and frees all memory in it (`DeletePool`), as dropping
    /// it does.
    pub fn DeletePool(&self, pool: Pool<'_>) {
        drop(pool);
    }

    /// Allocates memory from a pool (`AllocPooled`). `None` when there is not
    /// enough, or for a size of zero or above 2 GB. The memory goes back to
    /// the pool when the result is dropped.
    pub fn AllocPooled<'p>(&self, pool: &'p Pool<'_>, size: t::ULONG) -> Option<Pooled<'p>> {
        if size == 0 || size > i32::MAX as t::ULONG {
            return None;
        }
        // SAFETY: the pool exists and only this task, which made it, uses it.
        let memory = core::ptr::NonNull::new(unsafe { AllocPooled(self.as_raw(), pool.header.as_ptr(), size) })?;
        Some(Pooled { pool, memory: memory.cast(), size })
    }

    /// Returns memory to its pool (`FreePooled`), as dropping it does.
    pub fn FreePooled(&self, memory: Pooled<'_>) {
        drop(memory);
    }

    /// Allocates a signal bit of the calling task (`AllocSignal`): the one
    /// numbered `signalNum`, or any free one for -1. `None` when it is taken
    /// or none is free, and for numbers other than -1 to 31. The signal is
    /// freed when the result is dropped.
    ///
    /// ```no_run
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let signal = exec.AllocSignal(-1).ok_or("no signal")?;
    /// let arrived = exec.SetSignal(0, signal.mask()) & signal.mask() != 0;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocSignal(&self, signalNum: t::BYTE) -> Option<SignalBit<'_>> {
        if !(-1..=31).contains(&signalNum) {
            return None;
        }
        // SAFETY: the number is one AllocSignal defines.
        let number = unsafe { AllocSignal(self.as_raw(), signalNum) };
        // SAFETY: AllocSignal allocated the number in this task, and nothing else has it.
        (number >= 0).then(|| unsafe { SignalBit::from_raw(self, number as u8) }).flatten()
    }

    /// Frees a signal bit (`FreeSignal`), as dropping it does.
    pub fn FreeSignal(&self, signal: SignalBit<'_>) {
        drop(signal);
    }

    /// Stops the system switching to other tasks (`Forbid`) until the result
    /// is dropped. Interrupts still run, and a call that waits, as any DOS or
    /// device call may, lets other tasks run until it returns. Calls nest.
    /// Keep it short: nothing else in the system runs meanwhile.
    ///
    /// # Panics
    /// When task switching is already forbidden 128 deep, as after that
    /// many results were forgotten and not dropped: the count,
    /// `TDNestCnt`, is a `BYTE`, and one more would wrap it. So do
    /// [`Library::FindPort`], [`Library::FindSemaphore`] and
    /// [`Library::OpenResource`], which forbid during their search.
    ///
    /// ```no_run
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let forbidden = exec.Forbid();
    /// let running = exec.FindPort(c"REXX").is_some();
    /// exec.Permit(forbidden);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn Forbid(&self) -> Forbidden<'_> {
        // SAFETY: ExecBase is valid, and the count read is the calling task's.
        assert!(unsafe { (*self.as_raw()).TDNestCnt } < t::BYTE::MAX, "Forbid nested 128 deep: one more would wrap TDNestCnt");
        // SAFETY: Forbid nests, the count has room, and the result's drop is its one Permit.
        unsafe { Forbid(self.as_raw()) };
        Forbidden { exec: self }
    }

    /// Lets the system switch tasks again (`Permit`), as dropping the result
    /// of [`Library::Forbid`] does.
    pub fn Permit(&self, forbidden: Forbidden<'_>) {
        drop(forbidden);
    }

    /// Disables interrupts, and with them task switching (`Disable`), until
    /// the result is dropped. A call that waits enables them until it
    /// returns. Calls nest.
    ///
    /// # Safety
    /// The Autodoc: "DO NOT USE THIS CALL WITHOUT GOOD JUSTIFICATION. THIS
    /// CALL IS VERY DANGEROUS!" The result must be dropped, or given to
    /// [`Library::Enable`], within about 250 microseconds, and never
    /// forgotten: with interrupts disabled for longer, vital system
    /// functions, serial input above all, stop working normally.
    ///
    /// # Panics
    /// When interrupts are already disabled 128 deep: the count,
    /// `IDNestCnt`, is a `BYTE`, and one more would wrap it.
    pub unsafe fn Disable(&self) -> Disabled<'_> {
        // SAFETY: ExecBase is valid, and the count read is the calling task's.
        assert!(unsafe { (*self.as_raw()).IDNestCnt } < t::BYTE::MAX, "Disable nested 128 deep: one more would wrap IDNestCnt");
        // SAFETY: Disable nests, the count has room, the result's drop is its one Enable, and the caller answers for how long that takes.
        unsafe { Disable(self.as_raw()) };
        Disabled { exec: self }
    }

    /// Enables interrupts again (`Enable`), as dropping the result of
    /// [`Library::Disable`] does.
    pub fn Enable(&self, disabled: Disabled<'_>) {
        drop(disabled);
    }

    /// Creates a message port that signals the calling task
    /// (`CreateMsgPort`). `None` when out of memory or signals. The port is
    /// deleted when the result is dropped.
    ///
    /// ```no_run
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let port = exec.CreateMsgPort().ok_or("no port")?;
    /// if exec.Wait(port.signal_mask() | amiga_sys::types::SIGBREAKF_CTRL_C) & port.signal_mask() != 0 {
    ///     while let Some(message) = exec.GetMsg(&port) {
    ///         // SAFETY: the message came from this port and is replied once.
    ///         unsafe { exec.ReplyMsg(message) };
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    #[inline]
    pub fn CreateMsgPort(&self) -> Option<MsgPort<'_>> {
        // SAFETY: CreateMsgPort takes no arguments.
        let port = core::ptr::NonNull::new(unsafe { CreateMsgPort(self.as_raw()) })?;
        MsgPort::own(self, port)
    }

    /// Deletes a message port (`DeleteMsgPort`), as dropping it does.
    pub fn DeleteMsgPort(&self, port: MsgPort<'_>) {
        drop(port);
    }

    /// Takes the next message off a port (`GetMsg`), or `None` if there is
    /// none; it never waits. The message still belongs to its sender, who
    /// learns that it is free again from `ReplyMsg`.
    pub fn GetMsg(&self, port: &MsgPort<'_>) -> Option<core::ptr::NonNull<t::Message>> {
        // SAFETY: the port is valid while its guard exists.
        core::ptr::NonNull::new(unsafe { GetMsg(self.as_raw(), port.port.as_ptr()) })
    }

    /// Waits until a port has a message and returns the first one without
    /// taking it off the port (`WaitPort`); take it with [`Library::GetMsg`].
    /// It waits for as long as nothing arrives.
    pub fn WaitPort(&self, port: &MsgPort<'_>) -> Option<core::ptr::NonNull<t::Message>> {
        // SAFETY: the port is valid while its guard exists, and signals this
        // task, which the guard cannot leave.
        core::ptr::NonNull::new(unsafe { WaitPort(self.as_raw(), port.port.as_ptr()) })
    }

    /// Creates an I/O request of the type `R` that replies to `port`
    /// (`CreateIORequest`). The request owns the port from then on: both
    /// are deleted when the result is dropped. `None` when out of memory;
    /// the port is then deleted.
    ///
    /// ```no_run
    /// use amiga_sys::timer::{Command, Unit};
    /// use amiga_sys::types as t;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let port = exec.CreateMsgPort().ok_or("no port")?;
    /// let request = exec.CreateIORequest(port).ok_or("no request")?;
    /// let mut request = exec.OpenDevice(Unit::VBlank, request).map_err(|_| "no timer.device")?;
    /// // Half a second, or Ctrl-C.
    /// exec.SendIO(&mut request, Command::AddRequest(t::timeval { tv_secs: 0, tv_micro: 500_000 }));
    /// let signals = exec.Wait(request.signal_mask() | t::SIGBREAKF_CTRL_C);
    /// if exec.CheckIO(&request) {
    ///     assert_eq!(exec.WaitIO(&mut request), Some(0));
    /// } else {
    ///     exec.AbortIO(&request);
    ///     exec.WaitIO(&mut request);
    /// }
    /// // Dropping the request closes the device and deletes request and port.
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreateIORequest<'a, R: Request>(&self, port: MsgPort<'a>) -> Option<IORequest<'a, R>> {
        const { assert!(size_of::<R>() >= size_of::<t::IORequest>() && size_of::<R>() <= u16::MAX as usize) };
        // SAFETY: the port is valid and outlives the request, which owns it; the size is that of a request.
        let request = core::ptr::NonNull::new(unsafe { CreateIORequest(self.as_raw(), port.port.as_ptr(), size_of::<R>() as t::ULONG) })?;
        IORequest::own(port, request.cast())
    }

    /// Deletes an I/O request (`DeleteIORequest`) and gives back its reply
    /// port. Dropping the request deletes both.
    pub fn DeleteIORequest<'a, R: Request>(&self, request: IORequest<'a, R>) -> MsgPort<'a> {
        let (held, port) = crate::exit::take!(request, held, port);
        // The request is open on no device and not in progress: dropping its
        // state deletes it, once.
        drop(held);
        port
    }

    /// Opens a unit of a device with `request` (`OpenDevice`); the unit
    /// names the device and the flags. `Err` with the device's error code
    /// (`IOERR_OPENFAIL`, ...) when it does not open; the request and its
    /// port are then deleted. A device that is not in the ROM is only opened
    /// by a process, since loading it takes DOS; from a plain task the
    /// result is `Err(IOERR_OPENFAIL)`.
    pub fn OpenDevice<'a, U: Unit>(&self, unit: U, request: IORequest<'a, U::Request>) -> Result<DeviceRequest<'a, U>, t::BYTE> {
        if !U::ROM && !crate::in_process() {
            return Err(t::IOERR_OPENFAIL as t::BYTE);
        }
        // SAFETY: the name is the device's own, NUL-terminated; the request
        // is new or closed, of the device's type, with a reply port that
        // outlives it; unit number and flags are ones the device takes.
        match unsafe { OpenDevice(self.as_raw(), U::NAME.as_ptr().cast(), unit.number(), request.io(), unit.flags()) } {
            // SAFETY: OpenDevice opened the request on this unit, and it is idle.
            0 => Ok(unsafe { DeviceRequest::from_raw(request, unit) }),
            error => Err(error),
        }
    }

    /// Closes the device a request is open on (`CloseDevice`) and gives the
    /// request back, free to be opened again or deleted. A command still in
    /// progress is aborted and waited for first (`AbortIO`, `WaitIO`).
    pub fn CloseDevice<'a, U: Unit>(&self, request: DeviceRequest<'a, U>) -> IORequest<'a, U::Request> {
        let mut request = request.request;
        // SAFETY: the guard's state says how the request is.
        unsafe { request.held.close() };
        request
    }

    /// Performs a command and waits until it is complete (`DoIO`). The
    /// result is the request's `io_Error`: zero for success. `None`, with
    /// nothing done, while the request is in progress and when the unit does
    /// not take the command with these values. It waits as long as the
    /// command takes. Results are in [`DeviceRequest::read`].
    pub fn DoIO<U: Unit>(&self, request: &mut DeviceRequest<'_, U>, command: U::Command) -> Option<t::BYTE> {
        // SAFETY: the request is open, idle, marked active and holds a sound
        // command; the caller is the task its reply port signals.
        request.start(command).then(|| unsafe { DoIO(self.as_raw(), request.request.io()) })
    }

    /// Starts a command and returns without waiting for it (`SendIO`). The
    /// request is then in progress, and the device's, until
    /// [`Library::WaitIO`] has taken it back; its port's signal arrives when
    /// it is complete. False, with nothing started, while the request is
    /// already in progress and when the unit does not take the command with
    /// these values.
    pub fn SendIO<U: Unit>(&self, request: &mut DeviceRequest<'_, U>, command: U::Command) -> bool {
        if !request.start(command) {
            return false;
        }
        // SAFETY: the request is open, idle, marked active and holds a sound
        // command; it stays allocated and untouched until WaitIO.
        unsafe { SendIO(self.as_raw(), request.request.io()) };
        request.request.held.in_progress = true;
        true
    }

    /// True when a request started with [`Library::SendIO`] has completed
    /// and waits at its port to be taken back with [`Library::WaitIO`]
    /// (`CheckIO`). False while it is still in progress, and for a request
    /// with nothing to take back.
    pub fn CheckIO<U: Unit>(&self, request: &DeviceRequest<'_, U>) -> bool {
        // SAFETY: the request is valid and was started.
        request.in_progress() && !unsafe { CheckIO(self.as_raw(), request.request.io()) }.is_null()
    }

    /// Waits until a request started with [`Library::SendIO`] is complete
    /// and takes it back from its port (`WaitIO`). The result is its
    /// `io_Error`: zero for success, `IOERR_ABORTED` after an abort. `None`
    /// at once for a request that is not in progress. It waits as long as
    /// the command takes: ask with [`Library::CheckIO`] first, or abort.
    /// The port's signal may stay set when the request had already
    /// completed.
    pub fn WaitIO<U: Unit>(&self, request: &mut DeviceRequest<'_, U>) -> Option<t::BYTE> {
        // SAFETY: the request was started and not taken back, and the caller
        // is the task its reply port signals, which the guard cannot leave.
        core::mem::take(&mut request.request.held.in_progress).then(|| unsafe { WaitIO(self.as_raw(), request.request.io()) })
    }

    /// Asks the device to complete a request in progress early (`AbortIO`).
    /// The request stays in progress until [`Library::WaitIO`] has taken it
    /// back, which then does not wait long. Nothing happens for a request
    /// that is not in progress.
    pub fn AbortIO<U: Unit>(&self, request: &DeviceRequest<'_, U>) {
        if request.in_progress() {
            // SAFETY: the request was started on a device that is still open.
            unsafe { AbortIO(self.as_raw(), request.request.io()) };
        }
    }

    /// Finds a public message port by name (`FindPort`), with task switching
    /// forbidden during the search. The port's owner can remove it at any
    /// time: to use the result, call this and use it inside one
    /// [`Library::Forbid`].
    pub fn FindPort(&self, name: &core::ffi::CStr) -> Option<core::ptr::NonNull<t::MsgPort>> {
        let _forbidden = self.Forbid();
        // SAFETY: the name is NUL-terminated and the port list cannot change.
        core::ptr::NonNull::new(unsafe { FindPort(self.as_raw(), name.as_ptr().cast()) })
    }

    /// Finds a public signal semaphore by name (`FindSemaphore`), with task
    /// switching forbidden during the search. Its owner can remove it at any
    /// time: to use the result, call this and obtain the semaphore inside one
    /// [`Library::Forbid`].
    pub fn FindSemaphore(&self, name: &core::ffi::CStr) -> Option<core::ptr::NonNull<t::SignalSemaphore>> {
        let _forbidden = self.Forbid();
        // SAFETY: the name is NUL-terminated and the semaphore list cannot change.
        core::ptr::NonNull::new(unsafe { FindSemaphore(self.as_raw(), name.as_ptr().cast()) })
    }

    /// Finds a resource by name (`OpenResource`), with task switching
    /// forbidden during the search. There is nothing to close. The result is
    /// the resource's base, for the raw vectors of that resource.
    pub fn OpenResource(&self, name: &core::ffi::CStr) -> Option<core::ptr::NonNull<core::ffi::c_void>> {
        let _forbidden = self.Forbid();
        // SAFETY: the name is NUL-terminated and the resource list cannot change.
        core::ptr::NonNull::new(unsafe { OpenResource(self.as_raw(), name.as_ptr().cast()) })
    }
}

impl V45<'_> {
    /// Makes `list` an empty list (`NewMinList`). The header then points into
    /// itself, so it must stay where it is while nodes are linked to it.
    pub fn NewMinList(&self, list: &mut t::MinList) {
        // SAFETY: NewMinList only writes the three pointers of the header.
        unsafe { NewMinList(self.as_raw(), list) };
    }
}
