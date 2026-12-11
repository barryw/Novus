// Reviewed methods of the rexxsyslib.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 rexxsyslib.doc Autodocs,
// rexx/storage.h and rexx/rxslib.h.
//
// ARexx messaging is Exec messaging with a `RexxMsg`: `Port` is the message
// port of a host or a client, `RexxMsg` a message of the program's own,
// `Command` one that arrived and must be replied.

use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// An argument string from [`Library::CreateArgstring`], released when
/// dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]). Unlike a C string it knows its length and may hold NUL
/// bytes.
pub struct Argstring<'a> {
    library: &'a Library,
    string: core::ptr::NonNull<t::UBYTE>,
    held: crate::exit::Tracked<HeldArgstring>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Argstring<'_> {
    fn drop(&mut self) {}
}

/// An argument string to release, listed by [`crate::exit`].
struct HeldArgstring {
    rexx: Base,
    string: *mut t::UBYTE,
}

impl Drop for HeldArgstring {
    fn drop(&mut self) {
        // SAFETY: ARexx created this argstring and nothing else releases it.
        unsafe { DeleteArgstring(self.rexx, self.string) };
    }
}

impl<'a> Argstring<'a> {
    /// Takes over an argument string. With no memory to list it the string
    /// is released and the result is `None`.
    fn own(library: &'a Library, string: core::ptr::NonNull<t::UBYTE>) -> Option<Self> {
        // SAFETY: the value borrows `library`, so it cannot outlive the
        // handle's open; an unlisted state releases the string when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldArgstring { rexx: library.as_raw(), string: string.as_ptr() }, library.parent()) }.ok()?;
        Some(Self { library, string, held })
    }

    /// Wraps an argstring obtained elsewhere, which this value then owns.
    /// With no memory to list it the string is released and the result is
    /// `None`.
    ///
    /// # Safety
    /// `string` must be an argstring created by ARexx, such as a result
    /// string a host received, that nothing else releases or changes.
    pub unsafe fn from_raw(library: &'a Library, string: core::ptr::NonNull<t::UBYTE>) -> Option<Self> {
        Self::own(library, string)
    }

    /// The string's first byte, for raw vector calls and message slots.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::UBYTE> { self.string }

    /// Gives up the argstring without releasing it, as when it is put in a
    /// message that `ClearRexxMsg` or the receiver will release.
    ///
    /// # Safety
    /// Something must release the string: nothing does at exit.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::UBYTE> {
        let (held, string) = crate::exit::take!(self, held, string);
        core::mem::forget(held.into_inner());
        string
    }

    /// The string's bytes, as many as `LengthArgstring` counts.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: ARexx created the argstring with this length and nothing
        // changes or releases it while the guard is borrowed.
        unsafe { core::slice::from_raw_parts(self.string.as_ptr(), LengthArgstring(self.library.as_raw(), self.string.as_ptr()) as usize) }
    }
}

/// A new argument string of `bytes`, or NULL without memory or for more
/// than the 65535 bytes an argstring holds.
fn argstring(rexx: Base, bytes: &[u8]) -> *mut t::UBYTE {
    if bytes.len() > 65535 {
        return core::ptr::null_mut();
    }
    // SAFETY: the bytes are readable for their length, which an argstring can hold.
    unsafe { CreateArgstring(rexx, bytes.as_ptr(), bytes.len() as t::ULONG) }
}

/// The lock on the ARexx library base from [`Library::LockRexxBase`],
/// released when dropped, or when the program ends if it is forgotten or
/// the program panics while it is held (see [`crate::exit`]).
pub struct BaseLock<'a> {
    library: PhantomData<&'a Library>,
    held: crate::exit::Tracked<HeldBaseLock>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for BaseLock<'_> {
    fn drop(&mut self) {}
}

/// A lock on the library base to release, listed by [`crate::exit`], with
/// the task that holds it.
struct HeldBaseLock {
    rexx: Base,
    task: *mut t::Task,
}

impl Drop for HeldBaseLock {
    fn drop(&mut self) {
        // SAFETY: LockRexxBase(0) was called for this state, once, by
        // `task`. A semaphore lock is released by the task that holds it
        // only: at exit, one a thread that has ended held is not touched.
        unsafe {
            if crate::exec::FindTask(crate::exec_base(), core::ptr::null()) == self.task {
                UnlockRexxBase(self.rexx, 0);
            }
        }
    }
}

/// Why [`Port::new`] made no port.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortError {
    /// A public port of this name exists.
    Exists,
    /// No memory for the port's name.
    NoMemory,
    /// The message port given has a name already.
    Named,
}

impl core::fmt::Display for PortError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Exists => "a public port of this name exists",
            Self::NoMemory => "no memory for the port's name",
            Self::Named => "the message port has a name already",
        })
    }
}

impl core::error::Error for PortError {}

/// A message port that ARexx messages arrive at: the commands other
/// programs send to a public port, and the program's own messages coming
/// back from where [`Port::PutMsg`] sent them.
///
/// Dropping it replies a [`Command`] that was forgotten with `RC_FATAL`,
/// takes a public port out of the system's list, replies every command
/// still queued with `RC_FATAL`, waits until every message sent from it
/// has come back, frees those, and deletes the port. It waits for as long
/// as a receiver keeps a message.
///
/// A port that is forgotten is dropped so when the program ends (see
/// [`crate::exit`]).
pub struct Port<'a> {
    library: &'a Library,
    port: NonNull<t::MsgPort>,
    held: crate::exit::Tracked<HeldPort>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Port<'_> {
    fn drop(&mut self) {}
}

/// An ARexx port to take down, listed by [`crate::exit`].
struct HeldPort {
    rexx: Base,
    port: *mut t::MsgPort,
    /// The public name, in Exec memory, or NULL.
    name: *mut u8,
    /// How many messages sent from here have not come back.
    pending: Cell<usize>,
}

impl Drop for HeldPort {
    fn drop(&mut self) {
        let exec = crate::exec_base();
        // SAFETY: the port and its name are this value's own. Once out of
        // the list no new sender finds the port; what is queued is replied
        // or freed, and every message still out is waited for, as it will
        // be replied here. At exit the port may signal a task that is gone:
        // it is made to signal this one, or, with no signal free, polled.
        unsafe {
            let waits = crate::exec::adopt_port(self.port);
            if !self.name.is_null() {
                crate::exec::RemPort(exec, self.port);
            }
            loop {
                while let Some((message, command)) = take(self.port, &self.pending) {
                    drop(HeldMessage::new(self.rexx, message, command));
                }
                if self.pending.get() == 0 {
                    break;
                }
                if waits {
                    crate::exec::WaitPort(exec, self.port);
                }
            }
            crate::exec::delete_port(self.port);
            crate::exec::FreeVec(exec, self.name.cast());
        }
    }
}

/// Takes the next message off `port`, as [`Port::GetMsg`] does: one of the
/// program's own come back, or with `true` a command to reply.
fn take(port: *mut t::MsgPort, pending: &Cell<usize>) -> Option<(NonNull<t::RexxMsg>, bool)> {
    let exec = crate::exec_base();
    loop {
        // SAFETY: the port is valid; a message taken off it is readable
        // as an Exec message, and as a RexxMsg once its length says so.
        // One that is not ours to keep goes back to its sender; one
        // that was replied here by mistake has nobody waiting for it.
        unsafe {
            let message = NonNull::new(crate::exec::GetMsg(exec, port))?;
            let (kind, length) = ((*message.as_ptr()).mn_Node.ln_Type, (*message.as_ptr()).mn_Length);
            if u32::from(kind) == t::NT_REPLYMSG {
                if pending.get() > 0 {
                    pending.set(pending.get() - 1);
                    return Some((message.cast(), false));
                }
            } else if usize::from(length) >= size_of::<t::RexxMsg>() {
                return Some((message.cast(), true));
            } else {
                crate::exec::ReplyMsg(exec, message.as_ptr());
            }
        }
    }
}

/// An ARexx message to give back, listed by [`crate::exit`]: one of the
/// program's own, deleted with its argument strings, or a command, replied.
struct HeldMessage {
    rexx: Base,
    message: *mut t::RexxMsg,
    /// For a command, the results it is replied with; `None` for a message
    /// of the program's own.
    answer: Option<(t::LONG, t::LONG)>,
}

impl HeldMessage {
    /// A message of the program's own, or with `command` one to reply: with
    /// `RC_FATAL` unless [`Command::reply`] gives other results.
    fn new(rexx: Base, message: NonNull<t::RexxMsg>, command: bool) -> Self {
        Self { rexx, message: message.as_ptr(), answer: command.then_some((t::RC_FATAL as t::LONG, 0)) }
    }

    /// True if a message of the program's own came back with a result
    /// string: it asked for one (`RXFF_RESULT`), `rm_Result1` is zero and
    /// `rm_Result2` is not. That is the ARexx rule every host is trusted to
    /// keep.
    fn has_result(&self) -> bool {
        // SAFETY: the message is this state's own and not on its way.
        unsafe { (*self.message).rm_Action as u32 & t::RXFF_RESULT != 0 && (*self.message).rm_Result1 == 0 && (*self.message).rm_Result2 != 0 }
    }

    /// Releases the result string of a message of the program's own that
    /// came back with one, and clears both results.
    fn clear_result(&mut self) {
        // SAFETY: the message is this state's own and not on its way; by the
        // rule above a result string is one made for this program.
        unsafe {
            if self.has_result() {
                DeleteArgstring(self.rexx, (*self.message).rm_Result2 as *mut t::UBYTE);
            }
            ((*self.message).rm_Result1, (*self.message).rm_Result2) = (0, 0);
        }
    }
}

impl Drop for HeldMessage {
    fn drop(&mut self) {
        let message = self.message;
        match self.answer {
            // SAFETY: the command was received and is replied once, here;
            // the sender releases a result string it is given.
            Some((result1, result2)) => unsafe {
                ((*message).rm_Result1, (*message).rm_Result2) = (result1, result2);
                crate::exec::ReplyMsg(crate::exec_base(), message.cast());
            },
            None => {
                self.clear_result();
                // SAFETY: the message is this state's own and not on its way;
                // each slot that is not empty holds an argument string it owns.
                unsafe {
                    for arg in (*message).rm_Args {
                        if !arg.is_null() {
                            DeleteArgstring(self.rexx, arg);
                        }
                    }
                    DeleteRexxMsg(self.rexx, message);
                }
            }
        }
    }
}

/// What [`Port::GetMsg`] took off the port.
pub enum Arrived<'p, 'a> {
    /// A message the program sent with [`Port::PutMsg`], come back with
    /// its results.
    Reply(RexxMsg<'a>),
    /// A message from another program, or from this one, to reply to.
    Command(Command<'p>),
}

impl<'a> Port<'a> {
    /// Makes an ARexx port of a message port. With a name the port is made
    /// public (`AddPort`), which is what an ARexx host needs to be sent
    /// commands (`address NAME` in a script); the name is copied, and the
    /// check that no port of this name exists and the adding happen in one
    /// `Forbid`, as the name is taken in that instant. Without a name the
    /// port is good for sending commands and getting them back. On an error
    /// the message port is deleted.
    ///
    /// ```no_run
    /// use amiga_sys::rexxsyslib::{Arrived, Port};
    /// use amiga_sys::types as t;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let rexx = amiga_sys::Rexxsyslib::open(36)?;
    /// let port = Port::new(&rexx, exec.CreateMsgPort().ok_or("no port")?, Some(c"EXAMPLE"))?;
    /// // Ask ARexx to run a string program that sends one command back here.
    /// let mut message = rexx.CreateRexxMsg(&port, None, None).ok_or("no memory")?;
    /// message.set_action(t::RXCOMM | t::RXFF_STRING | t::RXFF_RESULT);
    /// message.set_arg(0, rexx.CreateArgstring(b"address EXAMPLE 'hello'; return 7"));
    /// port.PutMsg(c"REXX", message).map_err(|_| "ARexx is not running")?;
    /// loop {
    ///     port.WaitPort();
    ///     match port.GetMsg() {
    ///         Some(Arrived::Command(command)) => {
    ///             let known = command.arg(0) == Some(b"hello");
    ///             command.reply(if known { 0 } else { t::RC_ERROR as i32 }, 0, Some(b"world"));
    ///         }
    ///         Some(Arrived::Reply(mut message)) => {
    ///             assert_eq!(message.result1(), 0);
    ///             assert_eq!(message.result().as_ref().map(|result| result.as_bytes()), Some(&b"7"[..]));
    ///             break;
    ///         }
    ///         None => {}
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn new(rexx: &'a Library, port: crate::exec::MsgPort<'a>, name: Option<&CStr>) -> Result<Self, PortError> {
        let (exec, raw, mut copy) = (crate::exec_base(), port.as_raw().as_ptr(), core::ptr::null_mut::<u8>());
        let node = crate::exit::Reserved::new().ok_or(PortError::NoMemory)?;
        // SAFETY: the port is valid by its guard, which is given up only
        // when this value has taken the port over. The name is copied to
        // memory that lasts until the port is out of the public list again;
        // FindPort and AddPort run in one Forbid, which nests and is ended.
        unsafe {
            if !(*raw).mp_Node.ln_Name.is_null() {
                return Err(PortError::Named);
            }
            if let Some(name) = name {
                let bytes = name.to_bytes_with_nul();
                copy = crate::exec::AllocVec(exec, bytes.len() as t::ULONG, t::MEMF_PUBLIC).cast();
                if copy.is_null() {
                    return Err(PortError::NoMemory);
                }
                copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                crate::exec::Forbid(exec);
                let exists = !crate::exec::FindPort(exec, copy.cast()).is_null();
                if !exists {
                    (*raw).mp_Node.ln_Name = copy.cast();
                    (*raw).mp_Node.ln_Pri = 0;
                    crate::exec::AddPort(exec, raw);
                }
                crate::exec::Permit(exec);
                if exists {
                    crate::exec::FreeVec(exec, copy.cast());
                    return Err(PortError::Exists);
                }
            }
        }
        // SAFETY: the listed state deletes the port, and the value borrows
        // `rexx`, so it cannot outlive the handle's open.
        let (port, held) = unsafe {
            let port = port.into_raw();
            (port, node.list(HeldPort { rexx: rexx.as_raw(), port: port.as_ptr(), name: copy, pending: Cell::new(0) }, rexx.parent()))
        };
        Ok(Self { library: rexx, port, held })
    }

    /// The port, for raw vector calls. It belongs to the guard, and so does
    /// every message that arrives at it.
    pub fn as_raw(&self) -> NonNull<t::MsgPort> { self.port }

    /// The port's signal as a mask, for `Wait`.
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the port is valid while this value exists.
        1u32.checked_shl(unsafe { (*self.port.as_ptr()).mp_SigBit }.into()).unwrap_or(0)
    }

    /// Waits until a message is at the port (Exec's `WaitPort`); it is
    /// left there for [`Port::GetMsg`].
    pub fn WaitPort(&self) {
        // SAFETY: the port is valid and signals this task, which its
        // guard could not leave.
        unsafe { crate::exec::WaitPort(crate::exec_base(), self.port.as_ptr()) };
    }

    /// Takes the next message off the port (Exec's `GetMsg`), or `None` if
    /// there is none; it never waits. Without memory to list the message
    /// the result is `None` too, and the message stays at the port.
    ///
    /// A message that was replied is one of the program's own if any is
    /// out, and is dropped unseen otherwise. Any other message that is at
    /// least as long as a `RexxMsg` (`mn_Length`) is a command; a shorter
    /// one is replied untouched and the next looked at. Neither
    /// `IsRexxMsg` nor the `CheckRexxMsg` of amiga.lib can tell here: both
    /// are true only for a message sent by an ARexx program, and false for
    /// the `RexxMsg` another application sends directly
    /// ([`Library::IsRexxMsg`]). So a command is taken for what the sender
    /// of a message of this size says it is, as in every ARexx host.
    pub fn GetMsg(&self) -> Option<Arrived<'_, 'a>> {
        let node = crate::exit::Reserved::new()?;
        let (message, command) = take(self.port.as_ptr(), &self.held.pending)?;
        let state = HeldMessage::new(self.library.as_raw(), message, command);
        // SAFETY: a command borrows the port, whose state replies it first
        // if it is forgotten; a message of the program's own borrows the
        // library handle, as one CreateRexxMsg made does.
        Some(unsafe {
            if command {
                Arrived::Command(Command { library: self.library, message, port: PhantomData, held: node.list(state, self.held.parent()) })
            } else {
                Arrived::Reply(RexxMsg { library: self.library, message, held: node.list(state, self.library.parent()) })
            }
        })
    }

    /// Sends a message to the public port `name` (Exec's `PutMsg`):
    /// `c"REXX"` for ARexx itself, which runs the program in slot 0, or
    /// the port of an ARexx host, which is sent the command in slot 0. The
    /// port is looked up and the message sent in one `Forbid`, as a port
    /// may go at any other time. The message comes back to this port:
    /// [`Arrived::Reply`]. Its results are cleared first.
    ///
    /// The message comes back at once, as the error, if no such port
    /// exists or slot 0 is empty. The port named must be one that expects
    /// ARexx messages; any other program would take the message for
    /// something else.
    pub fn PutMsg(&self, name: &CStr, mut msg: RexxMsg<'a>) -> Result<(), RexxMsg<'a>> {
        let (exec, message) = (crate::exec_base(), msg.message.as_ptr());
        msg.held.clear_result();
        // SAFETY: the message is the guard's own and not on its way. It is
        // replied to this port, which is not deleted before it is back.
        // A port found under Forbid is valid until Permit.
        unsafe {
            if (*message).rm_Args[0].is_null() {
                return Err(msg);
            }
            (*message).rm_Node.mn_ReplyPort = self.port.as_ptr();
            crate::exec::Forbid(exec);
            let target = crate::exec::FindPort(exec, name.as_ptr().cast());
            if !target.is_null() {
                crate::exec::PutMsg(exec, target, message.cast());
            }
            crate::exec::Permit(exec);
            if target.is_null() {
                return Err(msg);
            }
        }
        // On its way the message is counted by the port, and it comes back
        // as a guard of its own.
        core::mem::forget(crate::exit::take!(msg, held).into_inner());
        self.held.pending.set(self.held.pending.get() + 1);
        Ok(())
    }
}

/// An ARexx message of the program's own, from [`Library::CreateRexxMsg`],
/// deleted with its argument strings when dropped, or when the program
/// ends if it is forgotten (see [`crate::exit`]). [`Port::PutMsg`] sends
/// it; it comes back as [`Arrived::Reply`].
///
/// Every slot that is not empty holds an argument string the message
/// owns. For integer arguments (`FillRexxMsg` with a mask) use the raw
/// vectors on a message taken out with [`RexxMsg::into_raw`].
pub struct RexxMsg<'a> {
    library: &'a Library,
    message: NonNull<t::RexxMsg>,
    held: crate::exit::Tracked<HeldMessage>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for RexxMsg<'_> {
    fn drop(&mut self) {}
}

impl<'a> RexxMsg<'a> {
    /// Takes over a message of the program's own. With no memory to list it
    /// the message is deleted and the result is `None`.
    fn own(library: &'a Library, message: NonNull<t::RexxMsg>) -> Option<Self> {
        // SAFETY: the value borrows `library`, so it cannot outlive the
        // handle's open; an unlisted state deletes the message when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(HeldMessage::new(library.as_raw(), message, false), library.parent()) }.ok()?;
        Some(Self { library, message, held })
    }

    /// Wraps a message obtained elsewhere, which this value then owns. With
    /// no memory to list it the message is deleted with its argument
    /// strings and the result is `None`.
    ///
    /// # Safety
    /// `message` must come from `CreateRexxMsg`, not be on its way, and be
    /// deleted by nothing else. Each of its 16 slots must be NULL or an
    /// argument string nothing else releases. Its `rm_Result2` must be zero
    /// unless `rm_Action` has `RXFF_RESULT`, `rm_Result1` is zero and it is
    /// an argument string nothing else releases.
    pub unsafe fn from_raw(library: &'a Library, message: NonNull<t::RexxMsg>) -> Option<Self> {
        Self::own(library, message)
    }

    /// The message, for raw vector calls. It belongs to the guard.
    pub fn as_raw(&self) -> NonNull<t::RexxMsg> { self.message }

    /// Gives up the message without deleting it or its argument strings.
    ///
    /// # Safety
    /// Something must delete the message and its argument strings: nothing
    /// does at exit.
    pub unsafe fn into_raw(self) -> NonNull<t::RexxMsg> {
        let (held, message) = crate::exit::take!(self, held, message);
        core::mem::forget(held.into_inner());
        message
    }

    /// `rm_Action`: the command code and its modifier flags.
    pub fn action(&self) -> t::ULONG {
        // SAFETY: the message is the guard's own.
        unsafe { (*self.message.as_ptr()).rm_Action as t::ULONG }
    }

    /// Sets `rm_Action`, which `CreateRexxMsg` leaves zero: `RXCOMM` (a
    /// command, or for ARexx a program) or `RXFUNC` with its argument
    /// count, and of the modifier flags `RXFF_RESULT`, `RXFF_STRING`,
    /// `RXFF_TOKEN` and `RXFF_NOIO`. Every other bit is cleared and every
    /// other command code becomes `RXCOMM`; `RXFF_NONRET` in particular,
    /// with which the message would not come back. The results of an
    /// earlier reply are cleared.
    pub fn set_action(&mut self, action: t::ULONG) {
        self.held.clear_result();
        let code = if action & t::RXCODEMASK == t::RXFUNC { t::RXFUNC } else { t::RXCOMM };
        let flags = action & (t::RXFF_RESULT | t::RXFF_STRING | t::RXFF_TOKEN | t::RXFF_NOIO | t::RXARGMASK);
        // SAFETY: the message is the guard's own and not on its way.
        unsafe {
            let message = self.message.as_ptr();
            ((*message).rm_Action, (*message).rm_Result1, (*message).rm_Result2) = ((code | flags) as t::LONG, 0, 0);
        }
    }

    /// Puts an argument string in slot `n` of `rm_Args` (0 to 15), or
    /// empties the slot; the message owns the string from then on, and
    /// what the slot held is released. False, with the string released,
    /// for a slot that does not exist.
    pub fn set_arg(&mut self, n: usize, arg: Option<Argstring<'a>>) -> bool {
        if n >= 16 {
            return false;
        }
        // SAFETY: the slot owns the string from here on, and the message's
        // state releases it with the message, also at exit.
        let arg = arg.map_or(core::ptr::null_mut(), |arg| unsafe { arg.into_raw() }.as_ptr());
        // SAFETY: the message is the guard's own and not on its way; a
        // slot that is not empty holds an argument string it owns.
        unsafe {
            let old = core::mem::replace(&mut (*self.message.as_ptr()).rm_Args[n], arg);
            if !old.is_null() {
                DeleteArgstring(self.library.as_raw(), old);
            }
        }
        true
    }

    /// The bytes of the argument string in slot `n`; `None` for an empty
    /// slot and one that does not exist.
    pub fn arg(&self, n: usize) -> Option<&[u8]> {
        // SAFETY: a slot that is not empty holds an argument string the
        // message owns, unchanged while the guard is borrowed.
        unsafe {
            let arg = *(*self.message.as_ptr()).rm_Args.get(n)?;
            (!arg.is_null()).then(|| core::slice::from_raw_parts(arg.cast_const(), LengthArgstring(self.library.as_raw(), arg) as usize))
        }
    }

    /// `rm_Result1` of a message that came back: the return code, zero
    /// for success.
    pub fn result1(&self) -> t::LONG {
        // SAFETY: the message is the guard's own.
        unsafe { (*self.message.as_ptr()).rm_Result1 }
    }

    /// `rm_Result2` of a message that came back, as a number: the
    /// secondary result when [`RexxMsg::result1`] is not zero. When it is
    /// zero and a result string was asked for, this is that string's
    /// address or zero: see [`RexxMsg::result`].
    pub fn result2(&self) -> t::LONG {
        // SAFETY: the message is the guard's own.
        unsafe { (*self.message.as_ptr()).rm_Result2 }
    }

    /// Takes the result string out of a message that came back: there is
    /// one if the message asked for it (`RXFF_RESULT`), `rm_Result1` is
    /// zero and `rm_Result2` is not. That is the ARexx rule every host is
    /// trusted to keep. A string that is not taken is released with the
    /// message, and so is one there is no memory to list: then the result
    /// is `None` too.
    pub fn result(&mut self) -> Option<Argstring<'a>> {
        if !self.held.has_result() {
            return None;
        }
        let node = crate::exit::Reserved::new()?;
        // SAFETY: the message is the guard's own; by the rule above the
        // result is an argument string made for this program, taken once.
        // The string borrows the library handle, as the message does.
        unsafe {
            let string = NonNull::new_unchecked(core::mem::replace(&mut (*self.message.as_ptr()).rm_Result2, 0) as *mut t::UBYTE);
            let held = node.list(HeldArgstring { rexx: self.library.as_raw(), string: string.as_ptr() }, self.library.parent());
            Some(Argstring { library: self.library, string, held })
        }
    }
}

/// A message that arrived at a [`Port`] and waits for its reply: a command
/// for a host, mostly. Dropped without [`Command::reply`] it is replied
/// with `RC_FATAL`; so is one that is forgotten, when its port goes or the
/// program ends (see [`crate::exit`]). The port cannot be dropped while it
/// exists.
pub struct Command<'p> {
    library: &'p Library,
    message: NonNull<t::RexxMsg>,
    port: PhantomData<&'p Port<'p>>,
    held: crate::exit::Tracked<HeldMessage>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for Command<'_> {
    fn drop(&mut self) {}
}

impl Command<'_> {
    /// The message, for raw vector calls such as `GetRexxVarFromMsg`. The
    /// guard replies to it.
    pub fn as_raw(&self) -> NonNull<t::RexxMsg> { self.message }

    /// `rm_Action`: the command code (`RXCOMM`, `RXFUNC`, ... under
    /// `RXCODEMASK`) and its modifier flags.
    pub fn action(&self) -> t::ULONG {
        // SAFETY: the message is at least a RexxMsg long, and the
        // program's to read until it is replied.
        unsafe { (*self.message.as_ptr()).rm_Action as t::ULONG }
    }

    /// The bytes of the argument string in slot `n`, as many as
    /// `LengthArgstring` counts: slot 0 of an `RXCOMM` message is the
    /// command, slot 0 of an `RXFUNC` message the function's name and
    /// slots 1 to its argument count the arguments. `None` for an empty
    /// slot, for a slot this kind of message does not have, and for
    /// every other kind of message.
    pub fn arg(&self, n: usize) -> Option<&[u8]> {
        let action = self.action();
        let slots = match action & t::RXCODEMASK {
            t::RXCOMM => 1,
            t::RXFUNC => 1 + (action & t::RXARGMASK) as usize,
            _ => 0,
        };
        if n >= slots {
            return None;
        }
        // SAFETY: the slot is one this message has; ARexx messages carry
        // argument strings there, which stay until the reply, and the
        // reply needs the guard back.
        unsafe {
            let arg = (*self.message.as_ptr()).rm_Args[n];
            (!arg.is_null()).then(|| core::slice::from_raw_parts(arg.cast_const(), LengthArgstring(self.library.as_raw(), arg) as usize))
        }
    }

    /// Replies (Exec's `ReplyMsg`) with the return code `rc` in
    /// `rm_Result1`. `rm_Result2` is `secondary` if `rc` is not zero. If
    /// it is zero, `rm_Result2` is a new argument string of `result` when
    /// there is one and the sender asked for it (`RXFF_RESULT`), which the
    /// sender then releases, and zero otherwise.
    ///
    /// False if the result string could not be made (no memory, or more
    /// than 65535 bytes): the reply was then `RC_FATAL` with `ERR10_003`,
    /// "no memory available".
    pub fn reply(mut self, rc: t::LONG, secondary: t::LONG, result: Option<&[u8]>) -> bool {
        let (mut results, mut made) = ((rc, if rc == 0 { 0 } else { secondary }), true);
        if let (0, Some(result), true) = (rc, result, self.action() & t::RXFF_RESULT != 0) {
            // The string is the sender's to release once it is in the reply.
            match argstring(self.library.as_raw(), result) {
                string if string.is_null() => (results, made) = ((t::RC_FATAL as t::LONG, t::ERR10_003 as t::LONG), false),
                string => results.1 = string as t::LONG,
            }
        }
        self.held.answer = Some(results);
        drop(crate::exit::take!(self, held));
        made
    }
}

impl Library {
    /// Copies bytes into a new argument string (`CreateArgstring`). `None`
    /// when memory is short, or for more than the 65535 bytes an argstring
    /// holds. The string is released when the result is dropped.
    ///
    /// ```no_run
    /// let rexx = amiga_sys::Rexxsyslib::open(37)?;
    /// let command = rexx.CreateArgstring(b"say 'hello'").ok_or("no memory")?;
    /// assert_eq!(rexx.LengthArgstring(&command), 11);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreateArgstring(&self, string: &[u8]) -> Option<Argstring<'_>> {
        let node = crate::exit::Reserved::new()?;
        let string = core::ptr::NonNull::new(argstring(self.as_raw(), string))?;
        // SAFETY: the value borrows this handle, so it cannot outlive its open.
        let held = unsafe { node.list(HeldArgstring { rexx: self.as_raw(), string: string.as_ptr() }, self.parent()) };
        Some(Argstring { library: self, string, held })
    }

    /// Releases an argument string (`DeleteArgstring`), as dropping it does.
    pub fn DeleteArgstring(&self, argstring: Argstring<'_>) {
        drop(argstring);
    }

    /// The length stored in an argument string (`LengthArgstring`), which
    /// counts any NUL bytes it holds.
    pub fn LengthArgstring(&self, argstring: &Argstring<'_>) -> t::ULONG {
        // SAFETY: ARexx created the argstring and the guard keeps it alive.
        unsafe { LengthArgstring(self.as_raw(), argstring.string.as_ptr()) }
    }

    /// Allocates an ARexx message (`CreateRexxMsg`) that will be replied
    /// to `port`, with empty slots and `rm_Action` zero: set it with
    /// [`RexxMsg::set_action`]. `extension` is the default file extension
    /// of the scripts it starts, "REXX" for `None`; `host` the name of
    /// their default host port, "REXX" for `None`. Both are stored as
    /// pointers, hence `'static`. `None` without memory. See [`Port::new`]
    /// for an example.
    pub fn CreateRexxMsg<'a>(&'a self, port: &Port<'a>, extension: Option<&'static CStr>, host: Option<&'static CStr>) -> Option<RexxMsg<'a>> {
        let node = crate::exit::Reserved::new()?;
        let text = |text: Option<&'static CStr>| text.map_or(core::ptr::null(), |text| text.as_ptr().cast());
        // SAFETY: the port is valid, and the message cannot be sent
        // through any other; the strings are NULL or last forever.
        let message = NonNull::new(unsafe { CreateRexxMsg(self.as_raw(), port.port.as_ptr(), text(extension), text(host)) })?;
        // SAFETY: the value borrows this handle, so it cannot outlive its open.
        let held = unsafe { node.list(HeldMessage::new(self.as_raw(), message, false), self.parent()) };
        Some(RexxMsg { library: self, message, held })
    }

    /// Deletes a message with its argument strings (`DeleteRexxMsg` after
    /// `ClearRexxMsg`), as dropping it does.
    pub fn DeleteRexxMsg(&self, packet: RexxMsg<'_>) {
        drop(packet);
    }

    /// Releases the argument strings in the first `count` slots of a
    /// message and empties the slots (`ClearRexxMsg`); a count above 16
    /// is 16. Each slot that is not empty is released with
    /// `DeleteArgstring` here and the vector is not called: its Autodoc
    /// does not say that it passes over an empty slot.
    pub fn ClearRexxMsg(&self, msgptr: &mut RexxMsg<'_>, count: usize) {
        for n in 0..count.min(16) {
            msgptr.set_arg(n, None);
        }
    }

    /// Fills the first slots of a message with argument strings made from
    /// `args`, one each (`FillRexxMsg` with a mask of zero); what those
    /// slots held is released first. False, with those slots empty, if
    /// memory ran out, and with nothing done unless there are 1 to 16
    /// strings.
    pub fn FillRexxMsg(&self, msgptr: &mut RexxMsg<'_>, args: &[&CStr]) -> bool {
        if args.is_empty() || args.len() > 16 {
            return false;
        }
        self.ClearRexxMsg(msgptr, args.len());
        // SAFETY: the message is the guard's own and not on its way; its
        // first slots hold NUL-terminated strings during the call, which
        // replaces each by an argument string or releases all it made.
        // Slots it failed on are emptied: they hold nothing of ours.
        unsafe {
            let slots = &raw mut (*msgptr.message.as_ptr()).rm_Args;
            for (n, arg) in args.iter().enumerate() {
                (*slots)[n] = arg.as_ptr().cast_mut().cast();
            }
            let filled = FillRexxMsg(self.as_raw(), msgptr.message.as_ptr(), args.len() as t::ULONG, 0) != 0;
            if !filled {
                (&mut (*slots))[..args.len()].fill(core::ptr::null_mut());
            }
            filled
        }
    }

    /// True if a message that arrived was sent by an ARexx program
    /// (`IsRexxMsg`): by `address` in a script, for which the interpreter
    /// sets the message's name. False for the `RexxMsg` another
    /// application made with `CreateRexxMsg` and sent directly, which is a
    /// command all the same. So this does not say whether a message is a
    /// `RexxMsg`; it says whether the raw `GetRexxVarFromMsg` and
    /// `SetRexxVarFromMsg`, which need a running ARexx program behind the
    /// message, can be thought of.
    pub fn IsRexxMsg(&self, msgptr: &Command<'_>) -> bool {
        // SAFETY: the message is at least a RexxMsg long and readable
        // until it is replied.
        unsafe { IsRexxMsg(self.as_raw(), msgptr.message.as_ptr()) != 0 }
    }

    /// Locks every resource of the ARexx library base (`LockRexxBase` with
    /// resource zero, the only one defined) until the result is dropped,
    /// or the program ends if it panics or is stopped meanwhile. `None`,
    /// with nothing locked, without memory to list the lock.
    ///
    /// # Safety
    /// The Autodoc calls this a semaphore lock and does not say whether it
    /// is shared or exclusive, nor that it nests. So: the task must not
    /// already hold it; it must hold it only briefly, must not wait or call
    /// anything that can wait while holding it, and must drop the guard
    /// itself, never forget it or leave it to another task. Until then every
    /// other ARexx client and ARexx itself may be blocked.
    #[must_use]
    pub unsafe fn LockRexxBase(&self) -> Option<BaseLock<'_>> {
        let node = crate::exit::Reserved::new()?;
        // SAFETY: zero is the one defined resource; the state unlocks it
        // once, on this task, and the caller keeps the rules above. The
        // guard borrows this handle, so it cannot outlive its open.
        unsafe {
            LockRexxBase(self.as_raw(), 0);
            let task = crate::exec::FindTask(crate::exec_base(), core::ptr::null());
            let held = node.list(HeldBaseLock { rexx: self.as_raw(), task }, self.parent());
            Some(BaseLock { library: PhantomData, held })
        }
    }

    /// Releases the lock on the library base (`UnlockRexxBase`), as dropping
    /// it does.
    pub fn UnlockRexxBase(&self, lock: BaseLock<'_>) {
        drop(crate::exit::take!(lock, held));
    }
}
