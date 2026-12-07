// Reviewed methods of the exec.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 exec.doc Autodocs.

/// Memory from [`Library::AllocVec`], freed when dropped. Its contents are
/// whatever the system left there unless `MEMF_CLEAR` was asked for, so it is
/// reached through pointers, not as a slice.
pub struct Allocation<'a> {
    exec: &'a Library,
    memory: core::ptr::NonNull<u8>,
    size: usize,
}

impl Allocation<'_> {
    /// The first byte.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size }

    /// Always false: a zero-size allocation is never made.
    pub fn is_empty(&self) -> bool { false }

    /// Gives up the memory without freeing it; free it with the raw `FreeVec`.
    pub fn into_raw(self) -> core::ptr::NonNull<u8> {
        let memory = self.memory;
        core::mem::forget(self);
        memory
    }
}

impl Drop for Allocation<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocVec returned this memory and nothing else frees it.
        unsafe { FreeVec(self.exec.as_raw(), self.memory.as_ptr().cast()) };
    }
}

/// Memory from [`Library::AllocMem`], freed with its size when dropped. Its
/// contents are whatever the system left there unless `MEMF_CLEAR` was asked
/// for, so it is reached through pointers, not as a slice.
pub struct Memory<'a> {
    exec: &'a Library,
    memory: core::ptr::NonNull<u8>,
    size: t::ULONG,
}

impl<'a> Memory<'a> {
    /// Wraps memory obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `memory` must be a block that `AllocMem` returned for `size` bytes and
    /// that nothing else frees.
    pub unsafe fn from_raw(exec: &'a Library, memory: core::ptr::NonNull<u8>, size: t::ULONG) -> Self {
        Self { exec, memory, size }
    }

    /// The first byte. The block is longword aligned.
    pub fn as_ptr(&self) -> *mut u8 { self.memory.as_ptr() }

    /// The size asked for, in bytes.
    pub fn len(&self) -> usize { self.size as usize }

    /// True for a block of no bytes, which [`Library::AllocMem`] never makes.
    pub fn is_empty(&self) -> bool { self.size == 0 }

    /// Gives up the memory without freeing it; free it with the raw `FreeMem`
    /// and [`Memory::len`].
    pub fn into_raw(self) -> core::ptr::NonNull<u8> {
        let memory = self.memory;
        core::mem::forget(self);
        memory
    }
}

impl Drop for Memory<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocMem returned this memory for this size and nothing else frees it.
        unsafe { FreeMem(self.exec.as_raw(), self.memory.as_ptr().cast(), self.size) };
    }
}

/// A memory pool from [`Library::CreatePool`], deleted with everything still
/// allocated in it when dropped. It cannot leave the task that created it,
/// which is the one task the pool vectors allow to use a pool.
pub struct Pool<'a> {
    exec: &'a Library,
    header: core::ptr::NonNull<core::ffi::c_void>,
}

impl<'a> Pool<'a> {
    /// Wraps a pool header obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `header` must be a pool that `CreatePool` returned, that nothing else
    /// deletes, and that no other task uses.
    pub unsafe fn from_raw(exec: &'a Library, header: core::ptr::NonNull<core::ffi::c_void>) -> Self {
        Self { exec, header }
    }

    /// The pool header, for raw vector calls.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.header }

    /// Gives up the pool without deleting it.
    pub fn into_raw(self) -> core::ptr::NonNull<core::ffi::c_void> {
        let header = self.header;
        core::mem::forget(self);
        header
    }
}

impl Drop for Pool<'_> {
    fn drop(&mut self) {
        // SAFETY: CreatePool returned this header and nothing else deletes it;
        // every `Pooled` borrowed from it is gone.
        unsafe { DeletePool(self.exec.as_raw(), self.header.as_ptr()) };
    }
}

/// Memory from [`Library::AllocPooled`], returned to its pool when dropped.
/// The pool cannot be deleted while it exists.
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
/// dropped. It cannot leave the task that allocated it.
pub struct SignalBit<'a> {
    exec: &'a Library,
    number: u8,
}

impl<'a> SignalBit<'a> {
    /// Wraps a signal bit obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `number` must be a signal that `AllocSignal` returned in the calling
    /// task and that nothing else frees.
    pub unsafe fn from_raw(exec: &'a Library, number: u8) -> Self { Self { exec, number } }

    /// The signal's bit number, 0 to 31.
    pub fn number(&self) -> u8 { self.number }

    /// The signal as a mask, for [`Library::Wait`] and [`Library::SetSignal`].
    pub fn mask(&self) -> t::ULONG { 1 << (self.number & 31) }

    /// Gives up the signal without freeing it, and returns its number.
    pub fn into_raw(self) -> u8 {
        let number = self.number;
        core::mem::forget(self);
        number
    }
}

impl Drop for SignalBit<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocSignal returned this number in this task (the guard
        // cannot be sent to another) and nothing else frees it.
        unsafe { FreeSignal(self.exec.as_raw(), self.number as t::BYTE) };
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

/// A message port from [`Library::CreateMsgPort`], deleted when dropped. It
/// signals the task that created it, and cannot leave that task.
///
/// A port that something else owns, such as a window's, can be borrowed as
/// `ManuallyDrop::new(MsgPort::from_raw(..))`.
pub struct MsgPort<'a> {
    exec: &'a Library,
    port: core::ptr::NonNull<t::MsgPort>,
}

impl<'a> MsgPort<'a> {
    /// Wraps a message port obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `port` must be an initialized message port that stays valid while this
    /// value is used, whose arrival action is `PA_SIGNAL` and whose
    /// `mp_SigTask` is the calling task. Unless the value is kept from
    /// dropping, `CreateMsgPort` must have made the port, nothing else may
    /// delete it, and every message sent to it must have been replied before
    /// the value is dropped.
    pub unsafe fn from_raw(exec: &'a Library, port: core::ptr::NonNull<t::MsgPort>) -> Self { Self { exec, port } }

    /// The port, for raw vector calls. Whoever sends a message to it must see
    /// that it is replied before the port is deleted.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::MsgPort> { self.port }

    /// The port's signal as a mask, for [`Library::Wait`].
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the port is valid while this value exists.
        1u32.checked_shl(unsafe { (*self.port.as_ptr()).mp_SigBit }.into()).unwrap_or(0)
    }

    /// Gives up the port without deleting it.
    pub fn into_raw(self) -> core::ptr::NonNull<t::MsgPort> {
        let port = self.port;
        core::mem::forget(self);
        port
    }
}

impl Drop for MsgPort<'_> {
    fn drop(&mut self) {
        // SAFETY: CreateMsgPort returned this port and nothing else deletes
        // it; only unsafe code can have sent it a message, and answers for it.
        unsafe { DeleteMsgPort(self.exec.as_raw(), self.port.as_ptr()) };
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
        Some(Allocation { exec: self, memory: memory.cast(), size: size as usize })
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
    pub fn AllocMem(&self, size: t::ULONG, requirements: t::ULONG) -> Option<Memory<'_>> {
        let requirements = self.request(size, requirements)?;
        // SAFETY: AllocMem accepts any size it can round and these requirements.
        let memory = core::ptr::NonNull::new(unsafe { AllocMem(self.as_raw(), size, requirements) })?;
        Some(Memory { exec: self, memory: memory.cast(), size })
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
        Some(Pool { exec: self, header })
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
        (number >= 0).then_some(SignalBit { exec: self, number: number as u8 })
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
    pub fn CreateMsgPort(&self) -> Option<MsgPort<'_>> {
        // SAFETY: CreateMsgPort takes no arguments.
        let port = core::ptr::NonNull::new(unsafe { CreateMsgPort(self.as_raw()) })?;
        Some(MsgPort { exec: self, port })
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
