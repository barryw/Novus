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
/// dropped. Unlike a C string it knows its length and may hold NUL bytes.
pub struct Argstring<'a> {
    library: &'a Library,
    string: core::ptr::NonNull<t::UBYTE>,
}

impl<'a> Argstring<'a> {
    /// Wraps an argstring obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `string` must be an argstring created by ARexx, such as a result
    /// string a host received, that nothing else releases or changes.
    pub unsafe fn from_raw(library: &'a Library, string: core::ptr::NonNull<t::UBYTE>) -> Self {
        Self { library, string }
    }

    /// The string's first byte, for raw vector calls and message slots.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::UBYTE> { self.string }

    /// Gives up the argstring without releasing it, as when it is put in a
    /// message that `ClearRexxMsg` or the receiver will release.
    pub fn into_raw(self) -> core::ptr::NonNull<t::UBYTE> {
        let string = self.string;
        core::mem::forget(self);
        string
    }

    /// The string's bytes, as many as `LengthArgstring` counts.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: ARexx created the argstring with this length and nothing
        // changes or releases it while the guard is borrowed.
        unsafe { core::slice::from_raw_parts(self.string.as_ptr(), LengthArgstring(self.library.as_raw(), self.string.as_ptr()) as usize) }
    }
}

impl Drop for Argstring<'_> {
    fn drop(&mut self) {
        // SAFETY: ARexx created this argstring and nothing else releases it.
        unsafe { DeleteArgstring(self.library.as_raw(), self.string.as_ptr()) };
    }
}

/// The lock on the ARexx library base from [`Library::LockRexxBase`],
/// released when dropped.
pub struct BaseLock<'a> {
    library: &'a Library,
}

impl Drop for BaseLock<'_> {
    fn drop(&mut self) {
        // SAFETY: LockRexxBase(0) was called for this guard, once.
        unsafe { UnlockRexxBase(self.library.as_raw(), 0) };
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
/// Dropping it takes a public port out of the system's list, replies every
/// command still queued with `RC_FATAL`, waits until every message sent
/// from it has come back, frees those, and deletes the port. It waits for
/// as long as a receiver keeps a message.
///
/// A port that is forgotten is dropped so when the program ends (see
/// [`crate::exit`]).
pub struct Port<'a> {
    library: &'a Library,
    port: NonNull<t::MsgPort>,
    held: crate::exit::Tracked<HeldPort>,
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
            let rexx = Library::from_raw(self.rexx);
            let port = NonNull::new_unchecked(self.port);
            let waits = crate::exec::adopt_port(self.port);
            if !self.name.is_null() {
                crate::exec::RemPort(exec, self.port);
            }
            loop {
                while take(&rexx, port, &self.pending).is_some() {}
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

/// Takes the next message off `port`, as [`Port::GetMsg`] does.
fn take<'p, 'a: 'p>(library: &'a Library, port: NonNull<t::MsgPort>, pending: &Cell<usize>) -> Option<Arrived<'p, 'a>> {
    let exec = crate::exec_base();
    loop {
        // SAFETY: the port is valid; a message taken off it is readable
        // as an Exec message, and as a RexxMsg once its length says so.
        // One that is not ours to keep goes back to its sender; one
        // that was replied here by mistake has nobody waiting for it.
        unsafe {
            let message = NonNull::new(crate::exec::GetMsg(exec, port.as_ptr()))?;
            let (kind, length) = ((*message.as_ptr()).mn_Node.ln_Type, (*message.as_ptr()).mn_Length);
            if u32::from(kind) == t::NT_REPLYMSG {
                if pending.get() > 0 {
                    pending.set(pending.get() - 1);
                    return Some(Arrived::Reply(RexxMsg { library, message: message.cast() }));
                }
            } else if usize::from(length) >= size_of::<t::RexxMsg>() {
                return Some(Arrived::Command(Command { library, message: message.cast(), port: PhantomData }));
            } else {
                crate::exec::ReplyMsg(exec, message.as_ptr());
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
    /// there is none; it never waits.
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
    pub fn GetMsg(&self) -> Option<Arrived<'_, 'a>> { take(self.library, self.port, &self.held.pending) }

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
        drop(msg.result());
        // SAFETY: the message is the guard's own and not on its way. It is
        // replied to this port, which is not deleted before it is back.
        // A port found under Forbid is valid until Permit.
        unsafe {
            if (*message).rm_Args[0].is_null() {
                return Err(msg);
            }
            ((*message).rm_Result1, (*message).rm_Result2) = (0, 0);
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
        core::mem::forget(msg);
        self.held.pending.set(self.held.pending.get() + 1);
        Ok(())
    }
}

/// An ARexx message of the program's own, from [`Library::CreateRexxMsg`],
/// deleted with its argument strings when dropped. [`Port::PutMsg`] sends
/// it; it comes back as [`Arrived::Reply`].
///
/// Every slot that is not empty holds an argument string the message
/// owns. For integer arguments (`FillRexxMsg` with a mask) use the raw
/// vectors on a message taken out with [`RexxMsg::into_raw`].
pub struct RexxMsg<'a> {
    library: &'a Library,
    message: NonNull<t::RexxMsg>,
}

impl<'a> RexxMsg<'a> {
    /// Wraps a message obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `message` must come from `CreateRexxMsg`, not be on its way, and be
    /// deleted by nothing else. Each of its 16 slots must be NULL or an
    /// argument string nothing else releases. Its `rm_Result2` must be zero
    /// unless `rm_Action` has `RXFF_RESULT`, `rm_Result1` is zero and it is
    /// an argument string nothing else releases.
    pub unsafe fn from_raw(library: &'a Library, message: NonNull<t::RexxMsg>) -> Self {
        Self { library, message }
    }

    /// The message, for raw vector calls. It belongs to the guard.
    pub fn as_raw(&self) -> NonNull<t::RexxMsg> { self.message }

    /// Gives up the message without deleting it or its argument strings.
    pub fn into_raw(self) -> NonNull<t::RexxMsg> {
        let message = self.message;
        core::mem::forget(self);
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
        drop(self.result());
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
        let arg = arg.map_or(core::ptr::null_mut(), |arg| arg.into_raw().as_ptr());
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
    /// message.
    pub fn result(&mut self) -> Option<Argstring<'a>> {
        // SAFETY: the message is the guard's own; by the rule above the
        // result is an argument string made for this program, taken once.
        unsafe {
            let message = self.message.as_ptr();
            if (*message).rm_Action as u32 & t::RXFF_RESULT == 0 || (*message).rm_Result1 != 0 {
                return None;
            }
            let string = NonNull::new(core::mem::replace(&mut (*message).rm_Result2, 0) as *mut t::UBYTE)?;
            Some(Argstring { library: self.library, string })
        }
    }
}

impl Drop for RexxMsg<'_> {
    fn drop(&mut self) {
        drop(self.result());
        // SAFETY: the message is the guard's own and not on its way; each
        // slot that is not empty holds an argument string it owns.
        unsafe {
            let message = self.message.as_ptr();
            for arg in (*message).rm_Args {
                if !arg.is_null() {
                    DeleteArgstring(self.library.as_raw(), arg);
                }
            }
            DeleteRexxMsg(self.library.as_raw(), message);
        }
    }
}

/// A message that arrived at a [`Port`] and waits for its reply: a command
/// for a host, mostly. Dropped without [`Command::reply`] it is replied
/// with `RC_FATAL`. The port cannot be dropped while it exists.
pub struct Command<'p> {
    library: &'p Library,
    message: NonNull<t::RexxMsg>,
    port: PhantomData<&'p Port<'p>>,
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

    /// Writes the results and replies.
    fn answer(&self, result1: t::LONG, result2: t::LONG) {
        // SAFETY: the message was received and is replied once: by `reply`,
        // which forgets the guard, or when the guard is dropped.
        unsafe {
            let message = self.message.as_ptr();
            ((*message).rm_Result1, (*message).rm_Result2) = (result1, result2);
            crate::exec::ReplyMsg(crate::exec_base(), message.cast());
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
    pub fn reply(self, rc: t::LONG, secondary: t::LONG, result: Option<&[u8]>) -> bool {
        let (mut results, mut made) = ((rc, if rc == 0 { 0 } else { secondary }), true);
        if let (0, Some(result), true) = (rc, result, self.action() & t::RXFF_RESULT != 0) {
            match self.library.CreateArgstring(result) {
                Some(string) => results.1 = string.into_raw().as_ptr() as t::LONG,
                None => (results, made) = ((t::RC_FATAL as t::LONG, t::ERR10_003 as t::LONG), false),
            }
        }
        self.answer(results.0, results.1);
        core::mem::forget(self);
        made
    }
}

impl Drop for Command<'_> {
    fn drop(&mut self) {
        self.answer(t::RC_FATAL as t::LONG, 0);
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
        if string.len() > 65535 {
            return None;
        }
        // SAFETY: the bytes are readable for their length, which an argstring can hold.
        let string = core::ptr::NonNull::new(unsafe { CreateArgstring(self.as_raw(), string.as_ptr(), string.len() as t::ULONG) })?;
        Some(Argstring { library: self, string })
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
        let text = |text: Option<&'static CStr>| text.map_or(core::ptr::null(), |text| text.as_ptr().cast());
        // SAFETY: the port is valid, and the message cannot be sent
        // through any other; the strings are NULL or last forever.
        let message = NonNull::new(unsafe { CreateRexxMsg(self.as_raw(), port.port.as_ptr(), text(extension), text(host)) })?;
        Some(RexxMsg { library: self, message })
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
    /// resource zero, the only one defined) until the result is dropped.
    ///
    /// # Safety
    /// The Autodoc calls this a semaphore lock and does not say whether it
    /// is shared or exclusive, nor that it nests. So: the task must not
    /// already hold it; it must hold it only briefly, must not wait or call
    /// anything that can wait while holding it, and must drop the guard
    /// itself, never forget it or leave it to another task. Until then every
    /// other ARexx client and ARexx itself may be blocked.
    #[must_use]
    pub unsafe fn LockRexxBase(&self) -> BaseLock<'_> {
        // SAFETY: zero is the one defined resource; the guard unlocks it
        // once, and the caller keeps the rules above.
        unsafe { LockRexxBase(self.as_raw(), 0) };
        BaseLock { library: self }
    }

    /// Releases the lock on the library base (`UnlockRexxBase`), as dropping
    /// it does.
    pub fn UnlockRexxBase(&self, lock: BaseLock<'_>) {
        drop(lock);
    }
}
