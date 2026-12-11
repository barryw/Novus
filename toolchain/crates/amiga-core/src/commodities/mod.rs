//! Owned broker for `commodities.library`.
#![doc = include_str!("guide.md")]

use amiga_sys::{commodities, exec, exec_base, types as t};
use core::ffi::CStr;
use core::fmt;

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

/// Registered Commodities broker; registration and message port close on
/// drop, and when the program ends however it ends: a panic, `exit` or a
/// forgotten broker leaves nothing in the commodities list or the input
/// stream.
pub struct Broker {
    // Declared first, so dropped first: it borrows `library`.
    broker: commodities::Broker<'static>,
    library: amiga_sys::Commodities,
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
        let library = amiga_sys::Commodities::open(37).map_err(|_| BrokerError::Library)?;
        let exec = amiga_sys::Exec::open(37).map_err(|_| BrokerError::Port)?;
        let port = exec.CreateMsgPort().ok_or(BrokerError::Port)?;
        let spec = commodities::NewBroker { nb_Name: name, nb_Title: title, nb_Descr: description, nb_Unique: t::NBU_UNIQUE as i16, nb_Flags: 0, nb_Pri: priority, nb_Port: Some(port) };
        // The broker takes the port over; the Exec handle it came from is not needed after.
        let broker = library.CxBroker(spec).map_err(|error| {
            BrokerError::Registration(match error {
                commodities::BrokerError::Dup => t::CBERR_DUP as i32,
                commodities::BrokerError::Version => t::CBERR_VERSION as i32,
                commodities::BrokerError::Code(code) => code,
                commodities::BrokerError::SysErr | commodities::BrokerError::NameTooLong => t::CBERR_SYSERR as i32,
            })
        })?;
        library.ActivateCxObj(&broker, true);
        // SAFETY: the lifetime stands for the open of `library`, which the
        // result owns and drops after the broker. The broker keeps the
        // library's base and its listing, never the handle's address, so
        // the handle may move with the result.
        let broker = unsafe { core::mem::transmute::<commodities::Broker<'_>, commodities::Broker<'static>>(broker) };
        Ok(Self { broker, library })
    }

    /// Returns the next queued control command, or waits for one or Ctrl-C.
    ///
    /// Queued commands are delivered before a pending Ctrl-C.
    pub fn next_event(&self) -> Event {
        let signal = self.broker.signal_mask();
        loop {
            // Drain before waiting: one signal can cover several queued messages.
            while let Some(message) = self.broker.GetMsg() {
                let (kind, id) = (self.library.CxMsgType(&message), self.library.CxMsgID(&message));
                drop(message);
                if kind == t::CXM_COMMAND {
                    if id == t::CXCMD_DISABLE as i32 {
                        self.library.ActivateCxObj(&self.broker, false);
                    } else if id == t::CXCMD_ENABLE as i32 {
                        self.library.ActivateCxObj(&self.broker, true);
                    }
                    return if id == t::CXCMD_KILL as i32 { Event::Kill } else { Event::Command(id) };
                }
            }
            // SAFETY: Wait takes any signal mask; the port's signal is this process's.
            let received = unsafe { exec::Wait(exec_base(), signal | t::SIGBREAKF_CTRL_C) };
            if received & t::SIGBREAKF_CTRL_C != 0 { return Event::CtrlC; }
        }
    }
}
