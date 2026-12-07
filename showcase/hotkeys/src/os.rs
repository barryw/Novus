//! The parts of AmigaOS that `amiga-sys` offers only as `unsafe` methods,
//! behind safe types of this program's own: the commodities broker and its
//! objects, ARexx messages, a public message port, a background shell
//! command, the search for a window by title, and a few raw structure reads.
//! Together with `gadgets.rs` this is all the unsafe code of the program.

use crate::config::from_latin1;
use crate::keys::{KEY_UP, Stroke};
use amiga_sys::dos::{self, OpenMode};
use amiga_sys::rexxsyslib::Argstring;
use amiga_sys::types as t;
use amiga_sys::locale::Catalog;
use amiga_sys::asl::RequestType;
use amiga_sys::intuition::Window;
use amiga_sys::{Asl, Commodities, Dos, Exec, Intuition, Locale, Rexxsyslib, Tags, exec, icon, intuition};
use std::cell::Cell;
use std::ffi::{CStr, CString};
use std::ptr::{NonNull, null_mut};

// ---------------------------------------------------------------- commodities

const ID_POPKEY: i32 = 1;
const ID_TAP: i32 = 2;
const ID_FIRST_HOTKEY: i32 = 16;

/// What arrived at the broker's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CxEvent {
    /// The hotkey that shows the settings window was pressed.
    PopKey,
    /// The hotkey added as number this (from 0) was pressed.
    Hotkey(usize),
    /// A key went down while the tap was on.
    Tap { code: u16, qualifier: u16 },
    /// A `CXCMD_` command from Exchange or from commodities itself.
    Command(u32),
}

/// Why the broker could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokerError {
    /// A broker of this name exists: the program is already running, and
    /// has been told to show its window.
    Running,
    NoPort,
    NoMemory,
    /// Another `CBERR_` code.
    System(i32),
}

/// Why a hotkey could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// Commodities cannot parse the description.
    BadDescription,
    NoMemory,
}

/// A filter with a sender and a translator attached, as `amiga.lib`'s
/// `HotKey()` builds it: a matching input event is reported to the port and
/// goes no further. The filter keeps a pointer to its description.
struct Hotkey {
    filter: NonNull<t::CxObj>,
    _description: CString,
}

/// This program's commodities broker with its port, deleted with every
/// object attached to it when dropped.
pub struct Broker<'l> {
    cx: &'l Commodities,
    exec: &'l Exec,
    port: exec::MsgPort<'l>,
    object: NonNull<t::CxObj>,
    /// A filter for every key press, first in the broker's list and switched
    /// off until [`Broker::set_tap`]. `None` only while `new` runs.
    tap: Option<NonNull<t::CxObj>>,
    /// What the tap's filter matches; the filter reads it in place.
    tap_ix: Box<t::IX>,
    popkey: Option<Hotkey>,
    hotkeys: Vec<Hotkey>,
}

impl<'l> Broker<'l> {
    /// Creates the broker, switched off. It is unique: where one of this
    /// name exists, that one receives `CXCMD_UNIQUE` and this call fails
    /// with [`BrokerError::Running`].
    pub fn new(cx: &'l Commodities, exec: &'l Exec, name: &CStr, title: &CStr, description: &CStr, priority: i8) -> Result<Self, BrokerError> {
        let port = exec.CreateMsgPort().ok_or(BrokerError::NoPort)?;
        let new = t::NewBroker {
            nb_Version: t::NB_VERSION as i8,
            nb_Name: name.as_ptr().cast_mut().cast(),
            nb_Title: title.as_ptr().cast_mut().cast(),
            nb_Descr: description.as_ptr().cast_mut().cast(),
            nb_Unique: (t::NBU_UNIQUE | t::NBU_NOTIFY) as i16,
            nb_Flags: t::COF_SHOW_HIDE as i16,
            nb_Pri: priority,
            nb_Port: port.as_raw().as_ptr(),
            nb_ReservedChannel: 0,
        };
        let mut error = 0;
        // SAFETY: the NewBroker has the current version and three
        // NUL-terminated strings, which the library copies during the call.
        // Its port is valid until this value is dropped, which deletes the
        // broker first and replies to every message before the port goes.
        // `error` is a writable LONG.
        let object = unsafe { cx.CxBroker(&new, &mut error) }.ok_or(match error as u32 {
            t::CBERR_DUP => BrokerError::Running,
            t::CBERR_SYSERR => BrokerError::NoMemory,
            _ => BrokerError::System(error),
        })?;
        let tap_ix = Box::new(t::IX {
            ix_Version: t::IX_VERSION as u8,
            ix_Class: t::IECLASS_RAWKEY as u8,
            ix_Code: 0,
            // Only the key-up bit is compared: any key going down matches.
            ix_CodeMask: KEY_UP,
            ix_Qualifier: 0,
            ix_QualMask: 0,
            ix_QualSame: 0,
        });
        let mut broker = Self { cx, exec, port, object, tap: None, tap_ix, popkey: None, hotkeys: Vec::new() };
        let tap = broker.chain(None, ID_TAP).ok_or(BrokerError::NoMemory)?;
        // SAFETY: `tap` and the broker are live objects and `tap` is in no
        // list yet. The expression has its version set and lives in a box
        // this value owns, so it outlives the filter, which is deleted with
        // the broker in `drop`.
        unsafe {
            cx.SetFilterIX(tap, &*broker.tap_ix);
            cx.ActivateCxObj(tap, 0);
            cx.AttachCxObj(broker.object, tap);
        }
        broker.tap = Some(tap);
        Ok(broker)
    }

    /// A filter for `description` (NULL: matches nothing yet) that sends
    /// `id` to the port and swallows the event. `None` without memory.
    /// The caller keeps `description` alive as long as the filter.
    fn chain(&self, description: Option<&CStr>, id: i32) -> Option<NonNull<t::CxObj>> {
        let text = description.map_or(0, |description| description.as_ptr() as i32);
        // SAFETY: each type gets the arguments it takes. The filter's
        // description is NULL or a NUL-terminated string its owner keeps
        // (see `Hotkey`); the sender's port is this broker's, valid until
        // after the objects are deleted and their messages replied; a
        // translator with no events swallows what reaches it. Each object is
        // either attached to the filter, and deleted with it, or deleted here.
        unsafe {
            let filter = self.cx.CreateCxObj(t::CX_FILTER, text, 0)?;
            let sender = self.cx.CreateCxObj(t::CX_SEND, self.port.as_raw().as_ptr() as i32, id);
            let translator = self.cx.CreateCxObj(t::CX_TRANSLATE, 0, 0);
            if let (Some(sender), Some(translator)) = (sender, translator) {
                self.cx.AttachCxObj(filter, sender);
                self.cx.AttachCxObj(filter, translator);
                return Some(filter);
            }
            self.cx.DeleteCxObj(sender);
            self.cx.DeleteCxObj(translator);
            self.cx.DeleteCxObj(filter);
            None
        }
    }

    fn hotkey(&self, description: &CStr, id: i32) -> Result<Hotkey, HotkeyError> {
        let description = description.to_owned();
        let filter = self.chain(Some(&description), id).ok_or(HotkeyError::NoMemory)?;
        // SAFETY: the filter is live and in no list; it is deleted with what
        // is attached to it, or attached to the live broker.
        unsafe {
            if self.cx.CxObjError(filter) != 0 {
                self.cx.DeleteCxObjAll(filter);
                return Err(HotkeyError::BadDescription);
            }
            self.cx.AttachCxObj(self.object, filter);
        }
        Ok(Hotkey { filter, _description: description })
    }

    fn delete(&self, hotkey: Hotkey) {
        // SAFETY: the filter is live until here and not used afterwards;
        // its description is dropped only after it.
        unsafe {
            self.cx.RemoveCxObj(hotkey.filter);
            self.cx.DeleteCxObjAll(hotkey.filter);
        }
    }

    /// Adds a hotkey, reported as [`CxEvent::Hotkey`] with its position
    /// among those added since the last [`Broker::clear_hotkeys`].
    pub fn add_hotkey(&mut self, description: &CStr) -> Result<(), HotkeyError> {
        let hotkey = self.hotkey(description, ID_FIRST_HOTKEY + self.hotkeys.len() as i32)?;
        self.hotkeys.push(hotkey);
        Ok(())
    }

    /// Removes every hotkey added with [`Broker::add_hotkey`].
    pub fn clear_hotkeys(&mut self) {
        while let Some(hotkey) = self.hotkeys.pop() {
            self.delete(hotkey);
        }
    }

    /// Sets the hotkey reported as [`CxEvent::PopKey`].
    pub fn set_popkey(&mut self, description: &CStr) -> Result<(), HotkeyError> {
        let hotkey = self.hotkey(description, ID_POPKEY)?;
        if let Some(old) = self.popkey.replace(hotkey) {
            self.delete(old);
        }
        Ok(())
    }

    /// Switches the broker, and so every hotkey, on or off.
    pub fn set_active(&self, active: bool) {
        // SAFETY: the broker object is live.
        unsafe { self.cx.ActivateCxObj(self.object, active.into()) };
    }

    /// Switches the tap on or off. While it is on every key press in the
    /// system is reported as [`CxEvent::Tap`] and reaches nothing else.
    pub fn set_tap(&self, on: bool) {
        // SAFETY: the tap is live as long as the broker.
        unsafe { self.cx.ActivateCxObj(self.tap, on.into()) };
    }

    /// The signal that says something arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// Takes the next message from the port and replies to it.
    pub fn next_event(&self) -> Option<CxEvent> {
        loop {
            let message = self.exec.GetMsg(&self.port)?;
            let cxm = message.cast::<t::CxMsg>();
            // SAFETY: the port is private and named only to commodities, so
            // what arrives is a commodity message from the broker or one of
            // its senders, not yet replied. The input event of a tap message
            // is read before the reply; its pointers are not followed.
            let event = unsafe {
                match (self.cx.CxMsgType(cxm), self.cx.CxMsgID(cxm)) {
                    (t::CXM_COMMAND, id) => Some(CxEvent::Command(id as u32)),
                    (t::CXM_IEVENT, ID_POPKEY) => Some(CxEvent::PopKey),
                    (t::CXM_IEVENT, ID_TAP) => self.cx.CxMsgData(cxm).map(|data| {
                        let event = data.cast::<t::InputEvent>().as_ptr();
                        CxEvent::Tap { code: (*event).ie_Code, qualifier: (*event).ie_Qualifier }
                    }),
                    (t::CXM_IEVENT, id) if id >= ID_FIRST_HOTKEY => Some(CxEvent::Hotkey((id - ID_FIRST_HOTKEY) as usize)),
                    _ => None,
                }
            };
            // SAFETY: received from the port above and replied once.
            unsafe { self.exec.ReplyMsg(message) };
            if event.is_some() {
                return event;
            }
        }
    }

    /// Puts key presses, each followed by its release, in the input stream
    /// of the whole system, in order.
    pub fn inject(&self, strokes: &[Stroke]) {
        let mut events: Vec<t::InputEvent> = strokes.iter().flat_map(|&stroke| [input_event(stroke, false), input_event(stroke, true)]).collect();
        let first = events.as_mut_ptr();
        for index in 1..events.len() {
            events[index - 1].ie_NextEvent = first.wrapping_add(index);
        }
        if !events.is_empty() {
            // SAFETY: the events are linked in order, the last one ends the
            // list with NULL, and commodities copies them during the call.
            // None is of class IECLASS_NEWPOINTERPOS.
            unsafe { self.cx.AddIEvents(first) };
        }
    }
}

impl Drop for Broker<'_> {
    fn drop(&mut self) {
        // SAFETY: the broker is live; this deletes it with the tap, the pop
        // key and the hotkeys attached to it, and none is used again.
        unsafe { self.cx.DeleteCxObjAll(self.object) };
        // What the senders sent before must be replied before the port goes.
        while let Some(message) = self.exec.GetMsg(&self.port) {
            // SAFETY: received from the port and replied once.
            unsafe { self.exec.ReplyMsg(message) };
        }
    }
}

fn input_event(stroke: Stroke, up: bool) -> t::InputEvent {
    let [code1, qualifier1, code2, qualifier2] = stroke.dead;
    t::InputEvent {
        ie_NextEvent: null_mut(),
        ie_Class: t::IECLASS_RAWKEY as u8,
        ie_SubClass: 0,
        ie_Code: stroke.code | if up { KEY_UP } else { 0 },
        ie_Qualifier: stroke.qualifier,
        ie_position: t::InputEvent__bindgen_ty_1 {
            ie_dead: t::InputEvent__bindgen_ty_1__bindgen_ty_2 { ie_prev1DownCode: code1, ie_prev1DownQual: qualifier1, ie_prev2DownCode: code2, ie_prev2DownQual: qualifier2 },
        },
        ie_TimeStamp: t::timeval { tv_secs: 0, tv_micro: 0 },
    }
}

/// An input expression with its version set, for `ParseIX` to fill.
pub fn blank_ix() -> t::IX {
    t::IX { ix_Version: t::IX_VERSION as u8, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 }
}

/// True if pressing the key matches the input expression (`MatchIX`).
pub fn matches(cx: &Commodities, ix: &t::IX, stroke: Stroke) -> bool {
    let ix = t::IX { ix_Version: t::IX_VERSION as u8, ..*ix };
    let event = input_event(stroke, false);
    match cx.v38() {
        // SAFETY: both are readable for the call; the expression has its
        // version set and the event's only pointer is NULL.
        Some(v38) => unsafe { v38.MatchIX(&event, &ix) },
        // Version 37 has no MatchIX: the same key, and no qualifier held
        // that the expression does not name.
        None => event.ie_Code & ix.ix_CodeMask == ix.ix_Code && stroke.qualifier & ix.ix_QualMask & !ix.ix_Qualifier == 0,
    }
}

// ---------------------------------------------------------------------- ARexx

/// The reply to an ARexx command this program sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RexxOutcome {
    /// The return code: 0 for success.
    pub rc: i32,
    /// The secondary result of a failed command.
    pub secondary: i32,
    /// The result string of a successful command, if it gave one.
    pub result: Option<Vec<u8>>,
}

/// Why an ARexx command was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// There is no public port of that name.
    NoPort,
    NoMemory,
}

/// A reply port and the ARexx commands sent from it. Dropping it waits for
/// every reply still owed: a message belongs to its receiver until then.
pub struct RexxClient<'l> {
    rexx: &'l Rexxsyslib,
    exec: &'l Exec,
    reply: exec::MsgPort<'l>,
    pending: Cell<usize>,
}

impl<'l> RexxClient<'l> {
    pub fn new(rexx: &'l Rexxsyslib, exec: &'l Exec) -> Option<Self> {
        Some(Self { rexx, exec, reply: exec.CreateMsgPort()?, pending: Cell::new(0) })
    }

    /// The signal that says a reply arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.reply.signal_mask()
    }

    /// How many commands have not been replied to yet.
    pub fn pending(&self) -> usize {
        self.pending.get()
    }

    /// Sends a command to the public port `port`, asking for a result
    /// string. The reply arrives later: see [`RexxClient::next_reply`].
    pub fn send(&self, port: &CStr, command: &[u8]) -> Result<(), SendError> {
        let argument = self.rexx.CreateArgstring(command).ok_or(SendError::NoMemory)?;
        // SAFETY: the reply port is valid until this value is dropped, which
        // waits for the message to come back first. NULL for the extension
        // and the host selects the defaults.
        let message = unsafe { self.rexx.CreateRexxMsg(self.reply.as_raw(), None::<&CStr>, None::<&CStr>) }.ok_or(SendError::NoMemory)?;
        // SAFETY: the message is new and this task's own until it is sent.
        // Slot 0 takes over the argstring, which `release` frees.
        unsafe {
            (*message.as_ptr()).rm_Args[0] = argument.into_raw().as_ptr();
            (*message.as_ptr()).rm_Action = (t::RXCOMM | t::RXFF_RESULT) as i32;
        }
        let sent = {
            let _forbidden = self.exec.Forbid();
            self.exec.FindPort(port).map(|target| {
                // SAFETY: the port was found and is used inside one Forbid,
                // so it exists. A RexxMsg starts with its Exec message,
                // which is queued nowhere and whose reply port is ours.
                unsafe { self.exec.PutMsg(target, message.cast::<t::Message>()) }
            })
        };
        if sent.is_none() {
            // SAFETY: never sent, with an argstring in slot 0.
            unsafe { self.release(message) };
            return Err(SendError::NoPort);
        }
        self.pending.set(self.pending.get() + 1);
        Ok(())
    }

    /// Takes the next reply from the port, if one has arrived.
    pub fn next_reply(&self) -> Option<RexxOutcome> {
        let message = self.exec.GetMsg(&self.reply)?.cast::<t::RexxMsg>();
        self.pending.set(self.pending.get().saturating_sub(1));
        // SAFETY: the port is private: only messages `send` created come
        // back to it, and one that has come back is this task's again.
        let (rc, second) = unsafe { ((*message.as_ptr()).rm_Result1, (*message.as_ptr()).rm_Result2) };
        // SAFETY: the message asked for a result string, so by the ARexx
        // protocol a nonzero second result of a successful command is an
        // argstring made for this task to release.
        let result = NonNull::new(second as *mut u8).filter(|_| rc == 0).map(|string| unsafe { Argstring::from_raw(self.rexx, string) }.as_bytes().to_vec());
        // SAFETY: back from its receiver, with our argstring in slot 0.
        unsafe { self.release(message) };
        Some(RexxOutcome { rc, secondary: if rc == 0 { 0 } else { second }, result })
    }

    /// Frees a message made by `send`.
    ///
    /// # Safety
    /// The message must be from `CreateRexxMsg`, hold an argstring in slot 0
    /// and nowhere else, and not be on its way: never sent, or returned.
    unsafe fn release(&self, message: NonNull<t::RexxMsg>) {
        // SAFETY: the caller keeps the rules above.
        unsafe {
            self.rexx.ClearRexxMsg(message, 1);
            self.rexx.DeleteRexxMsg(message);
        }
    }
}

impl Drop for RexxClient<'_> {
    fn drop(&mut self) {
        while self.pending.get() > 0 {
            self.exec.WaitPort(&self.reply);
            while self.next_reply().is_some() {}
        }
    }
}

/// Why the ARexx port could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostError {
    /// A public port of this name exists already.
    PortExists,
    NoPort,
}

/// A public message port that receives ARexx commands. Dropping it removes
/// the port and fails the commands still waiting in it.
pub struct RexxHost<'l> {
    rexx: &'l Rexxsyslib,
    exec: &'l Exec,
    port: exec::MsgPort<'l>,
    /// The port's name: the port points to it while it is public.
    _name: CString,
}

impl<'l> RexxHost<'l> {
    pub fn new(rexx: &'l Rexxsyslib, exec: &'l Exec, name: &CStr) -> Result<Self, HostError> {
        let name = name.to_owned();
        let port = exec.CreateMsgPort().ok_or(HostError::NoPort)?;
        let _forbidden = exec.Forbid();
        if exec.FindPort(&name).is_some() {
            return Err(HostError::PortExists);
        }
        // SAFETY: CreateMsgPort set the port's flags, signal and task and
        // nothing has been sent to it. The name is a NUL-terminated string
        // on the heap that this value owns until after RemPort in `drop`,
        // and the port stays where it is until then.
        unsafe {
            let raw = port.as_raw().as_ptr();
            (*raw).mp_Node.ln_Name = name.as_ptr().cast_mut();
            (*raw).mp_Node.ln_Pri = 0;
            exec.AddPort(raw);
        }
        Ok(Self { rexx, exec, port, _name: name })
    }

    /// The signal that says a command arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// Takes the next ARexx message from the port. A message too small to
    /// be one is replied to untouched.
    ///
    /// `IsRexxMsg` is not asked: it is true only for messages of the ARexx
    /// interpreter, and a program that sends a command with `CreateRexxMsg`
    /// and `PutMsg`, as this one does, is turned away by it. As for every
    /// ARexx host, what arrives at the port is taken for a `RexxMsg`.
    pub fn next_request(&self) -> Option<RexxRequest<'l>> {
        loop {
            let message = self.exec.GetMsg(&self.port)?;
            // SAFETY: every Exec message has this header, and the message is
            // ours to read until replied.
            let is_rexx = unsafe { usize::from((*message.as_ptr()).mn_Length) >= size_of::<t::RexxMsg>() };
            if is_rexx {
                return Some(RexxRequest { rexx: self.rexx, exec: self.exec, message: Some(message.cast()) });
            }
            // SAFETY: received from the port above and replied once.
            unsafe { self.exec.ReplyMsg(message) };
        }
    }
}

impl Drop for RexxHost<'_> {
    fn drop(&mut self) {
        // SAFETY: `new` added the port and it is still public. Afterwards
        // nobody finds it any more, and what arrived before is replied to
        // below, before the port itself is deleted.
        unsafe { self.exec.RemPort(self.port.as_raw()) };
        while let Some(request) = self.next_request() {
            drop(request);
        }
    }
}

/// An ARexx message received and not yet replied to. Dropped without a
/// reply, it fails with return code 20.
pub struct RexxRequest<'l> {
    rexx: &'l Rexxsyslib,
    exec: &'l Exec,
    message: Option<NonNull<t::RexxMsg>>,
}

impl RexxRequest<'_> {
    /// The command string; `None` if the message is not a command.
    pub fn command(&self) -> Option<Vec<u8>> {
        let message = self.message?.as_ptr();
        // SAFETY: the message is unreplied, so readable. Slot 0 of a command
        // message holds an argstring, which ends with a NUL, or NULL.
        unsafe {
            let argument = (*message).rm_Args[0];
            if (*message).rm_Action as u32 & t::RXCODEMASK != t::RXCOMM || argument.is_null() {
                return None;
            }
            Some(CStr::from_ptr(argument.cast()).to_bytes().to_vec())
        }
    }

    fn answer(&self, message: NonNull<t::RexxMsg>, rc: i32, secondary: i32, result: Option<&[u8]>) {
        // SAFETY: the message was received from the port and is not yet
        // replied, so its fields are this task's to read and set; after the
        // reply it is not touched. A result string is given only when the
        // sender asked for one, and then belongs to the sender.
        unsafe {
            let raw = message.as_ptr();
            let wanted = (*raw).rm_Action as u32 & t::RXFF_RESULT != 0;
            let (rc, second) = match result {
                _ if rc != 0 => (rc, secondary),
                Some(result) if wanted => match self.rexx.CreateArgstring(result) {
                    Some(string) => (0, string.into_raw().as_ptr() as i32),
                    None => (t::RC_FATAL as i32, t::ERR10_003 as i32),
                },
                _ => (0, 0),
            };
            (*raw).rm_Result1 = rc;
            (*raw).rm_Result2 = second;
            self.exec.ReplyMsg(message.cast::<t::Message>());
        }
    }

    /// Replies: with `result` as the result string for return code 0, if the
    /// sender asked for one, otherwise with `secondary` as the second result.
    pub fn reply(mut self, rc: i32, secondary: i32, result: Option<&[u8]>) {
        if let Some(message) = self.message.take() {
            self.answer(message, rc, secondary, result);
        }
    }
}

impl Drop for RexxRequest<'_> {
    fn drop(&mut self) {
        if let Some(message) = self.message.take() {
            self.answer(message, t::RC_FATAL as i32, 0, None);
        }
    }
}

// ------------------------------------------------------------ dos, intuition

/// Starts a shell command in the background, with no input and its output
/// discarded, and returns at once.
pub fn run_detached(dos: &Dos, command: &CStr) -> Result<(), dos::Error> {
    let input = dos.Open(c"NIL:", OpenMode::Old)?.into_raw();
    let output = match dos.Open(c"NIL:", OpenMode::New) {
        Ok(output) => output.into_raw(),
        Err(error) => {
            // SAFETY: opened above and taken out of its guard; closed once.
            drop(unsafe { dos::File::from_raw(dos, input, true) });
            return Err(error);
        }
    };
    let tags = Tags::new().tag(t::SYS_Input, input).tag(t::SYS_Output, output).tag(t::SYS_Asynch, true).tag(t::SYS_UserShell, true);
    // SAFETY: the caller is the program's main process, which has more than
    // 800 bytes of stack free. The command is NUL-terminated; the tags are
    // SYS_ tags that end with TAG_DONE and point to nothing; input and
    // output are two different open handles, which the asynchronous shell
    // closes when it ends.
    if unsafe { dos.SystemTagList(command, &tags) } != -1 {
        return Ok(());
    }
    let error = dos::Error { code: dos.IoErr() };
    // SAFETY: no shell was made, so the handles are still ours and are
    // closed once here; except that before V47 the failed call may have
    // closed the input already, so there it is left alone.
    unsafe {
        drop(dos::File::from_raw(dos, output, true));
        if dos.version() >= 47 {
            drop(dos::File::from_raw(dos, input, true));
        }
    }
    Err(error)
}

/// Brings the first window whose title starts with `title` (letter case
/// aside) to the front, with its screen, and activates it. False if there
/// is no such window.
pub fn pop_window(exec: &Exec, intuition: &Intuition, title: &[u8]) -> bool {
    // No other task runs from the search to the last call: the window's
    // owner cannot close it in between.
    let _forbidden = exec.Forbid();
    let found = {
        // SAFETY: the lock is held for this block only, in which nothing is
        // called and nothing waits. While it is held the lists of screens
        // and windows in IntuitionBase do not change, and a window's title
        // is NULL or a NUL-terminated string.
        unsafe {
            let _lock = intuition.LockIBase();
            let mut found = None;
            let mut screen = (*intuition.as_raw()).FirstScreen;
            while found.is_none() && !screen.is_null() {
                let mut window = (*screen).FirstWindow;
                while found.is_none() && !window.is_null() {
                    let name = (*window).Title;
                    if !name.is_null() && CStr::from_ptr(name.cast()).to_bytes().get(..title.len()).is_some_and(|start| start.eq_ignore_ascii_case(title)) {
                        found = Some((screen, window));
                    }
                    window = (*window).NextWindow;
                }
                screen = (*screen).NextScreen;
            }
            found
        }
    };
    let Some((screen, window)) = found else { return false };
    // SAFETY: the window was in Intuition's list a moment ago and its owner
    // has not run since, so it and its screen are open. The first two calls
    // only queue a request for Intuition; ScreenToFront comes last because
    // it may wait, which lets other tasks run.
    unsafe {
        intuition::WindowToFront(intuition.as_raw(), window);
        intuition::ActivateWindow(intuition.as_raw(), window);
        intuition::ScreenToFront(intuition.as_raw(), screen);
    }
    true
}

/// True if the program was started from Workbench and not from a shell.
pub fn started_from_workbench(exec: &Exec) -> bool {
    if !amiga_sys::in_process() {
        return false;
    }
    // SAFETY: the calling task is a process, so its Task is the start of a
    // Process structure, which lives as long as the program runs.
    exec.FindTask(None).is_some_and(|task| unsafe { (*task.cast::<t::Process>().as_ptr()).pr_CLI.is_null() })
}

/// The arguments of the shell command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShellArgs {
    pub priority: Option<i32>,
    pub popkey: Option<String>,
    pub popup: Option<String>,
    pub config: Option<String>,
    pub selftest: bool,
}

/// The template `ReadArgs` parses the command line by.
pub const TEMPLATE: &CStr = c"CX_PRIORITY/N/K,CX_POPKEY/K,CX_POPUP/K,CONFIG/K,SELFTEST/S";

/// Parses the command line (`ReadArgs`).
pub fn shell_args(dos: &Dos) -> Result<ShellArgs, dos::Error> {
    let mut array = [0i32; 5];
    let parsed = dos.ReadArgs(TEMPLATE, &mut array)?;
    // SAFETY: for each option given ReadArgs stored a pointer to a
    // NUL-terminated string, or for /N to a LONG, that lives until `parsed`
    // is dropped at the end of this function; the entry of an option not
    // given is still zero.
    let text = |value: i32| (value != 0).then(|| from_latin1(unsafe { CStr::from_ptr(value as *const core::ffi::c_char) }.to_bytes()));
    let args = ShellArgs {
        // SAFETY: as above.
        priority: (array[0] != 0).then(|| unsafe { *(array[0] as *const i32) }),
        popkey: text(array[1]),
        popup: text(array[2]),
        config: text(array[3]),
        selftest: array[4] != 0,
    };
    drop(parsed);
    Ok(args)
}

/// Runs `scope` on the icon with `types` as its tool types, then gives the
/// icon its own tool types back.
pub fn with_tool_types<R>(icon: &mut icon::DiskObject<'_>, types: &[&CStr], scope: impl FnOnce(&icon::DiskObject<'_>) -> R) -> R {
    let mut array: Vec<*mut u8> = types.iter().map(|text| text.as_ptr().cast_mut().cast()).collect();
    array.push(null_mut());
    let object = icon.as_raw().as_ptr();
    // SAFETY: the icon is borrowed exclusively. Its tool types become a
    // NULL-terminated array of NUL-terminated strings that outlive `scope`,
    // and the library's own array is back in place before the icon can be
    // freed.
    let own = unsafe { core::mem::replace(&mut (*object).do_ToolTypes, array.as_mut_ptr()) };
    let result = scope(icon);
    // SAFETY: as above.
    unsafe { (*object).do_ToolTypes = own };
    result
}

/// The tool types of an icon.
pub fn tool_types(icon: &icon::DiskObject<'_>) -> Vec<CString> {
    let mut types = Vec::new();
    // SAFETY: the icon is alive. Its `do_ToolTypes` is NULL or an array of
    // pointers to NUL-terminated strings that ends with NULL, all of them
    // the icon's own; they are copied before the borrow ends.
    unsafe {
        let mut next = (*icon.as_raw().as_ptr()).do_ToolTypes;
        while !next.is_null() && !(*next).is_null() {
            types.push(CStr::from_ptr((*next).cast()).to_owned());
            next = next.add(1);
        }
    }
    types
}

/// Asks the user for a file with the ASL file requester (V38), on the
/// screen of `window`, which sleeps meanwhile. `None` if the user cancels
/// or names no file, and without memory.
pub fn ask_file(asl: &Asl, window: &Window<'_>, title: &CStr, save: bool, initial: &CStr) -> Option<String> {
    let request = asl.AllocAslRequest(RequestType::File)?;
    // The requester starts in the directory and with the name of `initial`.
    let bytes = initial.to_bytes();
    let split = bytes.iter().rposition(|&byte| byte == b'/' || byte == b':').map_or(0, |at| at + 1);
    let drawer = CString::new(&bytes[..split]).ok()?;
    let file = CString::new(&bytes[split..]).ok()?;
    let tags = Tags::new()
        .tag(t::ASLFR_Window, window.as_raw())
        .tag(t::ASLFR_SleepWindow, true)
        .tag(t::ASLFR_PrivateIDCMP, true)
        .tag(t::ASLFR_TitleText, title)
        .tag(t::ASLFR_InitialDrawer, drawer.as_c_str())
        .tag(t::ASLFR_InitialFile, file.as_c_str())
        .tag(t::ASLFR_DoSaveMode, save)
        .tag(t::ASLFR_RejectIcons, true);
    // L1 gap: `AslRequest` and what the user chose have no safe form.
    // SAFETY: this is a process (`AllocAslRequest` checked that). The
    // requester is alive and used by this call alone; the tags are those of
    // a V38 file requester, and the library was opened as V38. The window
    // is borrowed, so it stays open, and it gets a port of the requester's
    // own. The strings outlive the requester, which is freed at the end of
    // this function. After a true result `fr_Drawer` and `fr_File` are
    // NUL-terminated strings of the requester's, copied before it is freed.
    let (drawer, file) = unsafe {
        if !asl.AslRequest(request.as_raw().as_ptr(), &tags) {
            return None;
        }
        let chosen = request.as_raw().cast::<t::FileRequester>().as_ptr();
        let text = |pointer: *const u8| if pointer.is_null() { String::new() } else { from_latin1(CStr::from_ptr(pointer.cast()).to_bytes()) };
        (text((*chosen).fr_Drawer.cast()), text((*chosen).fr_File.cast()))
    };
    if file.is_empty() {
        return None;
    }
    // What AddPart does: a separator unless the directory ends with one.
    Some(if drawer.is_empty() || drawer.ends_with([':', '/']) { format!("{drawer}{file}") } else { format!("{drawer}/{file}") })
}

/// Opens this program's catalog of translated strings, if the user's
/// language has one. `None` means the built-in English strings are used.
pub fn open_catalog(locale: &Locale) -> Option<Catalog<'_>> {
    // SAFETY: the condition is on the installation, not on this call: a file
    // installed as `hotkeys.catalog` must be a catalog compiled from this
    // program's `hotkeys.cd`.
    unsafe { locale.OpenCatalogA(None, c"hotkeys.catalog", Some(c"english"), None, 0) }
}
