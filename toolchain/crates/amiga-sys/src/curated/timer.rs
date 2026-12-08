// Reviewed methods of the timer.device handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 timer.doc Autodocs.
//
// `Library::open` opens the device with a `timerequest` of its own and closes
// it when dropped; `Library::from_raw` wraps the `io_Device` of a request
// opened elsewhere. A request for the device's commands is opened with
// `exec::Library::OpenDevice` on a `Unit`; its `device()` has the vectors.

/// True when the microseconds are "normalized" as the device requires:
/// below one million.
fn normalized(time: &t::timeval) -> bool { time.tv_micro < 1_000_000 }

/// A unit of `timer.device`, for [`crate::exec::Library::OpenDevice`] with a
/// `timerequest`. The units differ in what a request's time means and in
/// how they keep it.
///
/// ```no_run
/// use amiga_sys::timer::{Command, Unit};
/// use amiga_sys::types as t;
/// let exec = amiga_sys::Exec::open(37)?;
/// let port = exec.CreateMsgPort().ok_or("no port")?;
/// let request = exec.CreateIORequest(port).ok_or("no request")?;
/// let mut request = exec.OpenDevice(Unit::MicroHz, request).map_err(|_| "no timer.device")?;
/// // Wait 20 milliseconds.
/// exec.DoIO(&mut request, Command::AddRequest(t::timeval { tv_secs: 0, tv_micro: 20_000 }));
/// // The device's vectors, through the open request.
/// let mut now = t::timeval { tv_secs: 0, tv_micro: 0 };
/// request.device().GetSysTime(&mut now);
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Unit {
    /// `UNIT_MICROHZ`: waits for the time of a `timeval`, precise to a few
    /// microseconds, drifting under system load.
    MicroHz = t::UNIT_MICROHZ as u8,
    /// `UNIT_VBLANK`: waits for the time of a `timeval`, in steps of the
    /// vertical blank, stable and cheap. For half a second and longer.
    VBlank = t::UNIT_VBLANK as u8,
    /// `UNIT_ECLOCK`: as `UNIT_MICROHZ`, with the time an `EClockVal`, a
    /// count of E-Clock ticks.
    EClock = t::UNIT_ECLOCK as u8,
    /// `UNIT_WAITUNTIL`: waits until the system time is that of a
    /// `timeval` or later, in steps of the vertical blank.
    WaitUntil = t::UNIT_WAITUNTIL as u8,
    /// `UNIT_WAITECLOCK`: waits until the E-Clock, as `ReadEClock` returns
    /// it, is at an `EClockVal` or later.
    WaitEClock = t::UNIT_WAITECLOCK as u8,
}

impl Unit {
    /// True for the two units whose requests hold an `EClockVal`.
    pub fn eclock(self) -> bool { matches!(self, Unit::EClock | Unit::WaitEClock) }
}

/// A command of `timer.device` with its time, for
/// [`crate::exec::Library::DoIO`] and [`crate::exec::Library::SendIO`].
/// `TR_SETSYSTIME`, which sets the clock of the whole system, is left to
/// the raw vectors.
#[derive(Clone, Copy)]
pub enum Command {
    /// `TR_ADDREQUEST` on a unit that takes a `timeval` (`UNIT_MICROHZ`,
    /// `UNIT_VBLANK`, `UNIT_WAITUNTIL`): completes after this time, or at
    /// it. Refused for microseconds of a million or more, and on the
    /// E-Clock units. The request's `tr_time` is zero afterwards.
    AddRequest(t::timeval),
    /// `TR_ADDREQUEST` on a unit that takes an `EClockVal` (`UNIT_ECLOCK`,
    /// `UNIT_WAITECLOCK`): completes after this many E-Clock ticks, or at
    /// this count. Refused on the other units.
    AddEClock(t::EClockVal),
    /// `TR_GETSYSTIME`: puts the system time in the request's `tr_time`.
    GetSysTime,
}

// SAFETY: timer.device is in every ROM and takes a timerequest; the unit
// numbers are the NDK's; `prepare` writes the command and `tr_time` only.
// The commands hold numbers, complete when their time has come, and
// "may be forced to finish early with an AbortIO()/WaitIO() pair".
unsafe impl crate::exec::Unit for Unit {
    type Request = t::timerequest;
    type Command = Command;
    const NAME: &'static core::ffi::CStr = NAME;
    const ROM: bool = true;

    fn number(self) -> t::ULONG { self as t::ULONG }

    fn prepare(self, command: Command, request: &mut t::timerequest) -> bool {
        let (command, time) = match command {
            Command::AddRequest(time) if !self.eclock() && normalized(&time) => (t::TR_ADDREQUEST, time),
            Command::AddEClock(time) if self.eclock() => (t::TR_ADDREQUEST, t::timeval { tv_secs: time.ev_hi, tv_micro: time.ev_lo }),
            Command::GetSysTime => (t::TR_GETSYSTIME, t::timeval { tv_secs: 0, tv_micro: 0 }),
            _ => return false,
        };
        request.tr_node.io_Command = command as u16;
        request.tr_time = time;
        true
    }
}

/// The vectors of `timer.device` through a request that has it open, from
/// [`crate::exec::DeviceRequest::device`]: a [`Library`] that lasts as long
/// as the borrow of the request.
pub struct Device<'r>(Library, core::marker::PhantomData<&'r ()>);

impl core::ops::Deref for Device<'_> {
    type Target = Library;
    fn deref(&self) -> &Library { &self.0 }
}

impl crate::exec::DeviceRequest<'_, Unit> {
    /// The device the request is open on (its `io_Device`, the C program's
    /// `TimerBase`), for the vectors: `GetSysTime`, `AddTime`, `SubTime`,
    /// `CmpTime` and `ReadEClock`. They may be called while the request is
    /// in progress.
    pub fn device(&self) -> Device<'_> {
        // SAFETY: OpenDevice set `io_Device`, which only the device's close
        // changes, to the base of timer.device; the device stays open while
        // the request is borrowed.
        Device(unsafe { Library::from_raw((&raw const (*self.as_raw().as_ptr()).tr_node.io_Device).read().cast()) }, core::marker::PhantomData)
    }
}

impl Library {
    /// Adds `src` to `dest` (`AddTime`). Returns false, leaving `dest` as it
    /// was, when the microseconds of either are not below one million.
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// fn later(timer: &amiga_sys::Timer, seconds: u32) -> t::timeval {
    ///     let mut time = t::timeval { tv_secs: 0, tv_micro: 0 };
    ///     timer.GetSysTime(&mut time);
    ///     timer.AddTime(&mut time, &t::timeval { tv_secs: seconds, tv_micro: 0 });
    ///     time
    /// }
    /// ```
    pub fn AddTime(&self, dest: &mut t::timeval, src: &t::timeval) -> bool {
        if !normalized(dest) || !normalized(src) {
            return false;
        }
        // SAFETY: both point to timevals with normalized microseconds; dest is writable.
        unsafe { AddTime(self.as_raw(), dest, src) };
        true
    }

    /// Subtracts `src` from `dest` (`SubTime`). Returns false, leaving `dest`
    /// as it was, when the microseconds of either are not below one million.
    /// The Autodoc does not say what `dest` holds when `src` is the later
    /// time: compare with [`Library::CmpTime`] first.
    pub fn SubTime(&self, dest: &mut t::timeval, src: &t::timeval) -> bool {
        if !normalized(dest) || !normalized(src) {
            return false;
        }
        // SAFETY: both point to timevals with normalized microseconds; dest is writable.
        unsafe { SubTime(self.as_raw(), dest, src) };
        true
    }

    /// Compares two times (`CmpTime`): `Greater` when `dest` is the later
    /// one. The vector's own result has the opposite sign, -1 for a later
    /// `dest`. `None` when the microseconds of either are not below one
    /// million.
    pub fn CmpTime(&self, dest: &t::timeval, src: &t::timeval) -> Option<core::cmp::Ordering> {
        if !normalized(dest) || !normalized(src) {
            return None;
        }
        // SAFETY: both point to readable timevals with normalized microseconds.
        Some(0.cmp(&unsafe { CmpTime(self.as_raw(), dest, src) }))
    }

    /// Stores the current 64-bit E-Clock count in `dest` and returns the
    /// E-Clock's rate in ticks per second (`ReadEClock`).
    pub fn ReadEClock(&self, dest: &mut t::EClockVal) -> t::ULONG {
        // SAFETY: dest is a writable EClockVal.
        unsafe { ReadEClock(self.as_raw(), dest) }
    }

    /// Stores the system time in `dest` (`GetSysTime`). It starts at zero at
    /// power on, unless set with the device's `TR_SETSYSTIME` command, and
    /// never repeats or runs backwards unless set back.
    pub fn GetSysTime(&self, dest: &mut t::timeval) {
        // SAFETY: dest is a writable timeval.
        unsafe { GetSysTime(self.as_raw(), dest) };
    }
}
