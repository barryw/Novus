// Reviewed methods of the lowlevel.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 lowlevel.doc Autodocs.

/// A joystick or mouse port to read with [`Library::ReadJoyPort`]. The first
/// read makes the library claim the port's hardware; dropping this value
/// gives it back (`SetJoyPortAttrsA` with `SJA_Reinitialize`), and so does
/// the end of the program if it is forgotten (see [`crate::exit`]). Keep one
/// of these for a port: dropping one releases the port under any other,
/// whose next read claims it again.
pub struct JoyPort<'a> {
    lowlevel: core::marker::PhantomData<&'a Library>,
    port: t::ULONG,
    held: crate::exit::Tracked<HeldJoyPort>,
}

/// A port to give back, listed by [`crate::exit`].
struct HeldJoyPort {
    lowlevel: Base,
    port: t::ULONG,
    /// The port has been read, so the library has claimed its hardware.
    read: core::cell::Cell<bool>,
    /// An open of the library of this value's own: the library keeps the
    /// port claimed until it is given back, so it must stay open until then,
    /// also when the handle the port was made from is not the one that
    /// opened it.
    pin: *mut t::Library,
}

impl Drop for HeldJoyPort {
    fn drop(&mut self) {
        let tags = crate::Tags::new().tag(t::SJA_Reinitialize, 0u32);
        // SAFETY: `new` found the 40.27 vector and a port in range, and the
        // list is terminated; the open is this value's own, closed once,
        // after the port is released. The library keeps one reader at a
        // time, not one task, so any task may give a port back.
        unsafe {
            if self.read.get() {
                SetJoyPortAttrsA(self.lowlevel, self.port, tags.as_ptr());
            }
            crate::exec::CloseLibrary(crate::exec_base(), self.pin);
        }
    }
}

impl<'a> JoyPort<'a> {
    /// Port 0 to 3 of an open lowlevel.library. `None` for any other number,
    /// for a library older than version 40 revision 27, which has no vector
    /// that releases a port (read it there with the raw `ReadJoyPort`), and
    /// without memory to list the result.
    pub fn new(lowlevel: &'a Library, port: t::ULONG) -> Option<Self> {
        // SAFETY: the base is open; its revision is read.
        let revision = unsafe { (*lowlevel.as_raw().cast::<t::Library>()).lib_Revision };
        if port > 3 || (lowlevel.version() == 40 && revision < 27) {
            return None;
        }
        // SAFETY: ExecBase is valid and NAME is NUL-terminated.
        let pin = unsafe { crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), 0) };
        if pin.is_null() {
            return None;
        }
        let state = HeldJoyPort { lowlevel: lowlevel.as_raw(), port, read: core::cell::Cell::new(false), pin };
        // SAFETY: the value borrows `lowlevel`; an unlisted state closes the pin when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, lowlevel.parent()) }.ok()?;
        Some(Self { lowlevel: core::marker::PhantomData, port, held })
    }

    /// The port number.
    pub fn number(&self) -> t::ULONG { self.port }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and give the state back under it.
impl Drop for JoyPort<'_> {
    fn drop(&mut self) {}
}

/// A routine the library calls from an interrupt, added with
/// [`Library::AddKBInt`], [`Library::AddTimerInt`] or
/// [`Library::AddVBlankInt`]. Dropping this value removes it (`RemKBInt`,
/// `RemTimerInt` after `StopTimerInt`, `RemVBlankInt`), and so does the end
/// of the program however it ends, if it is forgotten or the program panics,
/// exits, is broken with Ctrl-C or crashes first (see [`crate::exit`]). That
/// is before the heap is freed and the program unloaded, so the routine and
/// its data need only last as long as the program. Once removed, the
/// routine is called no more: the library calls it from an interrupt, which
/// runs to its end before the removing task goes on.
pub struct Interrupt<'a> {
    lowlevel: core::marker::PhantomData<&'a Library>,
    held: crate::exit::Tracked<HeldInterrupt>,
}

/// What a routine was added to, which says how it is removed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Keyboard,
    Timer,
    VBlank,
}

/// A routine to remove, listed by [`crate::exit`].
struct HeldInterrupt {
    lowlevel: Base,
    source: Source,
    handle: t::APTR,
    /// An open of the library of this value's own, as [`JoyPort`] has: the
    /// routine must be removed through an open library, also when the
    /// handle it came from did not open it.
    pin: *mut t::Library,
}

impl Drop for HeldInterrupt {
    fn drop(&mut self) {
        // SAFETY: the handle came from the add of this source and is removed
        // once, here; the open is this value's own, closed after it. The
        // Autodoc does not say that RemTimerInt stops the timer, so it is
        // stopped first.
        unsafe {
            match self.source {
                Source::Keyboard => RemKBInt(self.lowlevel, self.handle),
                Source::Timer => {
                    StopTimerInt(self.lowlevel, self.handle);
                    RemTimerInt(self.lowlevel, self.handle);
                }
                Source::VBlank => RemVBlankInt(self.lowlevel, self.handle),
            }
            crate::exec::CloseLibrary(crate::exec_base(), self.pin);
        }
    }
}

impl Interrupt<'_> {
    /// Starts the timer of a routine added with [`Library::AddTimerInt`]
    /// (`StartTimerInt`): the routine runs `microseconds` from now, and every
    /// `microseconds` after that if `continuous`. False, and nothing
    /// started, for a routine of another source, or for more than 90,000
    /// microseconds, the most the Autodoc allows.
    pub fn start_timer(&self, microseconds: u32, continuous: bool) -> bool {
        if self.held.source != Source::Timer || microseconds > 90_000 {
            return false;
        }
        // SAFETY: the handle is a timer interrupt's, not yet removed, and the
        // interval is in range.
        unsafe { StartTimerInt(self.held.lowlevel, self.held.handle, microseconds, t::BOOL::from(continuous)) };
        true
    }

    /// Stops the timer [`Interrupt::start_timer`] started (`StopTimerInt`);
    /// nothing for a routine of another source.
    pub fn stop_timer(&self) {
        if self.held.source == Source::Timer {
            // SAFETY: the handle is a timer interrupt's, not yet removed.
            unsafe { StopTimerInt(self.held.lowlevel, self.held.handle) };
        }
    }
}

// As for JoyPort: the listed state removes the routine.
impl Drop for Interrupt<'_> {
    fn drop(&mut self) {}
}

/// Adds `routine` with `data` to `source` and lists it for removal.
///
/// # Safety
/// As for the method of that source.
unsafe fn add_interrupt(lowlevel: &Library, source: Source, routine: t::APTR, data: t::APTR) -> Option<Interrupt<'_>> {
    // SAFETY: ExecBase is valid and NAME is NUL-terminated; the caller
    // vouches for the routine and its data. A handle not listed is removed
    // when the state is dropped.
    unsafe {
        let pin = crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), 0);
        if pin.is_null() {
            return None;
        }
        let base = lowlevel.as_raw();
        let handle = match source {
            Source::Keyboard => AddKBInt(base, routine, data),
            Source::Timer => AddTimerInt(base, routine, data),
            Source::VBlank => AddVBlankInt(base, routine, data),
        };
        if handle.is_null() {
            crate::exec::CloseLibrary(crate::exec_base(), pin);
            return None;
        }
        let state = HeldInterrupt { lowlevel: base, source, handle, pin };
        let held = crate::exit::Tracked::with_parent(state, lowlevel.parent()).ok()?;
        Some(Interrupt { lowlevel: core::marker::PhantomData, held })
    }
}

impl Library {
    /// Adds `routine` to the keyboard interrupt (`AddKBInt`): it is called
    /// for each key the keyboard sends, whichever window has the input
    /// focus, until the result is dropped. `None` if another routine has the
    /// keyboard, as only one in the whole system can, or without memory to
    /// list the result.
    ///
    /// # Safety
    /// `routine` must be code that follows the interrupt rules: it is entered
    /// in an interrupt with the rawkey code in D0, `data` in A1 and `routine`
    /// in A5, must preserve A2-A4, A7 and D2-D7, and must return with D0 set
    /// to 0. The routine and whatever `data` points to must stay valid until
    /// the result is dropped or the program ends.
    pub unsafe fn AddKBInt(&self, routine: t::APTR, data: t::APTR) -> Option<Interrupt<'_>> {
        // SAFETY: as the caller promises.
        unsafe { add_interrupt(self, Source::Keyboard, routine, data) }
    }

    /// Takes a CIA timer for `routine` (`AddTimerInt`), which runs once
    /// [`Interrupt::start_timer`] starts the timer, until the result is
    /// dropped. `None` if no CIA timer is free, or without memory to list
    /// the result.
    ///
    /// # Safety
    /// `routine` must be code that follows the interrupt rules: it is entered
    /// in an interrupt with `data` in A1 and `routine` in A5, must preserve
    /// A2-A4, A7 and D2-D7, and must return with D0 set to 0. The routine and
    /// whatever `data` points to must stay valid until the result is dropped
    /// or the program ends. The program may hold one such result at a time:
    /// the Autodoc allows no second call before the first is removed.
    pub unsafe fn AddTimerInt(&self, routine: t::APTR, data: t::APTR) -> Option<Interrupt<'_>> {
        // SAFETY: as the caller promises.
        unsafe { add_interrupt(self, Source::Timer, routine, data) }
    }

    /// Adds `routine` to the vertical blank interrupt (`AddVBlankInt`): it is
    /// called every vertical blank until the result is dropped. `None` if
    /// another routine has the vertical blank, as only one in the whole
    /// system can, or without memory to list the result.
    ///
    /// # Safety
    /// `routine` must be code that follows the interrupt rules: it is entered
    /// in the vertical blank interrupt with `data` in A1 and `routine` in A5,
    /// must preserve A2-A4, A7 and D2-D7, and must return with D0 set to 0.
    /// The routine and whatever `data` points to must stay valid until the
    /// result is dropped or the program ends.
    pub unsafe fn AddVBlankInt(&self, routine: t::APTR, data: t::APTR) -> Option<Interrupt<'_>> {
        // SAFETY: as the caller promises.
        unsafe { add_interrupt(self, Source::VBlank, routine, data) }
    }

    /// The device on a joystick or mouse port and its state (`ReadJoyPort`):
    /// compare the result masked with `JP_TYPE_MASK` to the `JP_TYPE_`
    /// values, then test the `JPF_` bits. A port another task is reading
    /// gives `JP_TYPE_NOTAVAIL`. The first call for a port makes the library
    /// claim the port's hardware, which it keeps until the [`JoyPort`] is
    /// dropped.
    ///
    /// ```no_run
    /// use amiga_sys::lowlevel::JoyPort;
    /// use amiga_sys::types::{JPF_BUTTON_RED, JP_TYPE_JOYSTK, JP_TYPE_MASK};
    /// let lowlevel = amiga_sys::Lowlevel::open(40)?;
    /// let port = JoyPort::new(&lowlevel, 1).ok_or("lowlevel.library is older than 40.27")?;
    /// let state = lowlevel.ReadJoyPort(&port);
    /// let fire = state & JP_TYPE_MASK == JP_TYPE_JOYSTK && state & JPF_BUTTON_RED != 0;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ReadJoyPort(&self, port: &JoyPort<'_>) -> t::ULONG {
        port.held.read.set(true);
        // SAFETY: the port is in range and the caller is a task, not an interrupt.
        unsafe { ReadJoyPort(self.as_raw(), port.port) }
    }

    /// The language the user chose, one of the `LANG_` values
    /// (`GetLanguageSelection`); `LANG_UNKNOWN` if none was chosen and when
    /// the caller is not a process. The Autodoc does not say where the
    /// choice is kept; nonvolatile storage, the only place the NDK offers a
    /// game system for it, is read with DOS and so needs a process.
    pub fn GetLanguageSelection(&self) -> t::UBYTE {
        if !crate::in_process() {
            return t::LANG_UNKNOWN as t::UBYTE;
        }
        // SAFETY: the vector takes no arguments and the caller is a process.
        unsafe { GetLanguageSelection(self.as_raw()) }
    }

    /// Fills in `kq_Pressed` for the rawkey code in `kq_KeyCode` of each
    /// entry (`QueryKeys`). The keys are read whichever window has the input
    /// focus. A code above `IECODE_KEY_CODE_LAST` (0x77), the last key code
    /// devices/inputevent.h defines, is reported as not pressed without
    /// being passed on: the Autodoc gives no range the library checks, and
    /// version 47 reports code 0x7F as pressed with no key down.
    pub fn QueryKeys(&self, queryArray: &mut [t::KeyQuery]) {
        let key = |query: &t::KeyQuery| u32::from(query.kq_KeyCode) <= t::IECODE_KEY_CODE_LAST;
        // Runs of rawkey codes go to the library; every other entry is a run of its own.
        for run in queryArray.chunk_by_mut(|first, second| key(first) && key(second)) {
            if !key(&run[0]) {
                run[0].kq_Pressed = 0;
                continue;
            }
            // The Autodoc declares the count a UBYTE and the SFD a LONG: at most
            // 255 entries a call are right for both.
            for chunk in run.chunks_mut(255) {
                // SAFETY: the chunk is writable for `chunk.len()` entries, each with a defined key code.
                unsafe { QueryKeys(self.as_raw(), chunk.as_mut_ptr(), chunk.len() as t::LONG) };
            }
        }
    }

    /// The time since the last call with the same `context`
    /// (`ElapsedTime`), as seconds in the high 16 bits and a fraction in the
    /// low 16, at most about 16 hours. The first call with a context returns
    /// a meaningless value: start with a zeroed one and ignore that result.
    pub fn ElapsedTime(&self, context: &mut t::EClockVal) -> t::ULONG {
        // SAFETY: the context is two writable longwords of any value.
        unsafe { ElapsedTime(self.as_raw(), context) }
    }
}
