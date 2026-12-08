//! Owned broker for `commodities.library`.
#![doc = include_str!("guide.md")]

use crate::Library;
use amiga_sys::{commodities, exec, exec_base, types as t};
use core::ffi::CStr;
use core::fmt;
use core::ptr;

/// Failure to create a Commodities broker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokerError {
    /// `commodities.library` version 37 is unavailable.
    Library,
    /// Exec could not allocate a message port.
    Port,
    /// A broker name, title, or description exceeds its NDK limit.
    TextTooLong,
    /// `CxBroker` rejected the specification; value is its `CBERR_*` code.
    Registration(i32),
}

impl fmt::Display for BrokerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library => f.write_str("commodities.library unavailable"),
            Self::Port => f.write_str("cannot create commodity message port"),
            Self::TextTooLong => f.write_str("commodity text exceeds NDK limit"),
            Self::Registration(code) => write!(f, "cannot register commodity broker ({code})"),
        }
    }
}

/// Control message from Exchange or Ctrl-C from the current process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Exchange asked the commodity to exit.
    Kill,
    /// The user pressed Ctrl-C.
    CtrlC,
    /// Another Commodities command ID, such as enable or disable.
    Command(i32),
}

/// Registered Commodities broker; registration and message port close on drop.
pub struct Broker {
    library: Library,
    port: *mut t::MsgPort,
    object: *mut t::CxObj,
}

impl Broker {
    /// Registers and activates a uniquely named broker.
    ///
    /// Commodities copies all three strings. Text limits are from
    /// `libraries/commodities.h`; NUL terminators are not counted.
    pub fn open(name: &CStr, title: &CStr, description: &CStr) -> Result<Self, BrokerError> {
        Self::with_priority(name, title, description, 0)
    }

    /// Registers and activates a uniquely named broker at `priority` in the
    /// Commodities list, as a commodity's `CX_PRIORITY` tool type sets it;
    /// 0 is normal. Commodities only places a broker when it registers.
    pub fn with_priority(name: &CStr, title: &CStr, description: &CStr, priority: i8) -> Result<Self, BrokerError> {
        if name.to_bytes().len() >= t::CBD_NAMELEN as usize
            || title.to_bytes().len() >= t::CBD_TITLELEN as usize
            || description.to_bytes().len() >= t::CBD_DESCRLEN as usize
        {
            return Err(BrokerError::TextTooLong);
        }
        let library = Library::open(commodities::NAME, 37).ok_or(BrokerError::Library)?;
        // SAFETY: the port stays owned by the broker until Drop.
        let port = unsafe { exec::CreateMsgPort(exec_base()) };
        if port.is_null() { return Err(BrokerError::Port); }
        let mut broker = Self { library, port, object: ptr::null_mut() };
        let spec = t::NewBroker {
            nb_Version: t::NB_VERSION as i8,
            nb_Name: name.as_ptr().cast_mut().cast(),
            nb_Title: title.as_ptr().cast_mut().cast(),
            nb_Descr: description.as_ptr().cast_mut().cast(),
            nb_Unique: t::NBU_UNIQUE as i16,
            nb_Flags: 0,
            nb_Pri: priority,
            nb_Port: port,
            nb_ReservedChannel: 0,
        };
        let mut error = 0;
        // SAFETY: strings live for this synchronous call, and the port stays live.
        broker.object = unsafe { commodities::CxBroker(broker.library.raw().cast(), &spec, &mut error) };
        if broker.object.is_null() { return Err(BrokerError::Registration(error)); }
        // SAFETY: the object is live until Drop.
        unsafe { commodities::ActivateCxObj(broker.library.raw().cast(), broker.object, 1) };
        Ok(broker)
    }

    /// Returns the next queued control command, or waits for one or Ctrl-C.
    ///
    /// Queued commands are delivered before a pending Ctrl-C.
    pub fn next_event(&self) -> Event {
        let base = self.library.raw().cast();
        // SAFETY: the live port owns this signal bit.
        let signal = unsafe { 1u32 << (*self.port).mp_SigBit };
        loop {
            // Drain before waiting: one signal can cover several queued messages.
            loop {
                // SAFETY: each message stays live until ReplyMsg.
                let message = unsafe { exec::GetMsg(exec_base(), self.port) };
                if message.is_null() { break; }
                let kind = unsafe { commodities::CxMsgType(base, message.cast()) };
                let id = unsafe { commodities::CxMsgID(base, message.cast()) };
                unsafe { exec::ReplyMsg(exec_base(), message) };
                if kind == t::CXM_COMMAND {
                    if id == t::CXCMD_DISABLE as i32 {
                        unsafe { commodities::ActivateCxObj(base, self.object, 0) };
                    } else if id == t::CXCMD_ENABLE as i32 {
                        unsafe { commodities::ActivateCxObj(base, self.object, 1) };
                    }
                    return if id == t::CXCMD_KILL as i32 { Event::Kill } else { Event::Command(id) };
                }
            }
            // SAFETY: this process owns the live broker port.
            let received = unsafe { exec::Wait(exec_base(), signal | t::SIGBREAKF_CTRL_C) };
            if received & t::SIGBREAKF_CTRL_C != 0 { return Event::CtrlC; }
        }
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        // SAFETY: the broker is detached before its port and library close.
        unsafe {
            if !self.object.is_null() {
                commodities::DeleteCxObjAll(self.library.raw().cast(), self.object);
            }
            loop {
                let message = exec::GetMsg(exec_base(), self.port);
                if message.is_null() { break; }
                exec::ReplyMsg(exec_base(), message);
            }
            exec::DeleteMsgPort(exec_base(), self.port);
        }
    }
}
