//! The public port behind `#[arexx_host]`.

use super::{Commands, ERROR_ACTION_NOT_KNOWN, RexxError, dispatch_bytes};
use alloc::ffi::CString;
use alloc::format;
use alloc::string::{String, ToString};
use amiga_sys::rexxsyslib::{Arrived, Port, PortError};
use amiga_sys::{Exec, Rexxsyslib, types as t};
use core::fmt;

/// The Ctrl-C break signal, for [`Host::wait`].
pub const CTRL_C: u32 = t::SIGBREAKF_CTRL_C;

/// Why no ARexx host port was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostError {
    /// `rexxsyslib.library` is not installed.
    NoRexx,
    /// Out of memory for the port.
    NoMemory,
    /// The port name and its `.1` to `.99` forms are all taken.
    NameTaken,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoRexx => "rexxsyslib.library is not available",
            Self::NoMemory => "no memory for the ARexx port",
            Self::NameTaken => "every ARexx port name is taken",
        })
    }
}

impl core::error::Error for HostError {}

/// The ARexx system library, open while this value lives. Make host ports
/// with [`Rexx::host`].
pub struct Rexx {
    exec: Exec,
    rexx: Rexxsyslib,
}

impl Rexx {
    /// Opens `rexxsyslib.library`. ARexx itself (RexxMast) need not run
    /// for a host to exist, only for scripts to reach it.
    pub fn open() -> Result<Self, HostError> {
        let exec = Exec::open(37).map_err(|_| HostError::NoRexx)?;
        let rexx = Rexxsyslib::open(36).map_err(|_| HostError::NoRexx)?;
        Ok(Self { exec, rexx })
    }

    /// Makes the public port of `C`: `C::PORT`, or `C::PORT.1`, `.2`, and
    /// so on when a program already has that name.
    pub fn host<C: Commands>(&self) -> Result<Host<'_>, HostError> {
        for number in 0..100 {
            let name = if number == 0 { C::PORT.to_string() } else { format!("{}.{number}", C::PORT) };
            let text = CString::new(name.clone()).map_err(|_| HostError::NameTaken)?;
            let port = self.exec.CreateMsgPort().ok_or(HostError::NoMemory)?;
            match Port::new(&self.rexx, port, Some(&text)) {
                Ok(port) => return Ok(Host { rexx: self, port, name }),
                Err(PortError::Exists) => continue,
                Err(_) => return Err(HostError::NoMemory),
            }
        }
        Err(HostError::NameTaken)
    }
}

/// A public ARexx port taking commands for a [`Commands`] type. Dropping it
/// removes the port and replies `RC` 20 to every command still queued; so
/// does the end of the program however it ends, a panic in a command
/// included, which replies `RC` 20 to that command too.
pub struct Host<'r> {
    rexx: &'r Rexx,
    port: Port<'r>,
    name: String,
}

impl Host<'_> {
    /// The port's name, which scripts `address`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The port's signal, to `Wait` on with a program's other signals.
    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// Waits for a command or any of `signals`; returns the signals that
    /// arrived. Follow with [`Host::dispatch`].
    pub fn wait(&self, signals: u32) -> u32 {
        self.rexx.exec.Wait(self.signal_mask() | signals)
    }

    /// Runs every command waiting at the port and replies to each: `RC` 0
    /// with the `RESULT` string when the script asked for one, or the
    /// command's error. `RC2` is also set as a script variable on ARexx
    /// V45 and later. Returns how many commands ran; never waits.
    pub fn dispatch<C: Commands>(&self, app: &mut C) -> usize {
        let mut count = 0;
        while let Some(arrived) = self.port.GetMsg() {
            let Arrived::Command(command) = arrived else { continue };
            count += 1;
            let reply = match command.arg(0) {
                Some(line) if command.action() & t::RXCODEMASK == t::RXCOMM => dispatch_bytes(app, line),
                _ => Err(RexxError::error(ERROR_ACTION_NOT_KNOWN)),
            };
            match reply {
                Ok(result) => {
                    command.reply(0, 0, result.as_deref());
                }
                Err(error) => {
                    if let (Some(v45), Ok(value)) = (self.rexx.rexx.v45(), CString::new(error.rc2.to_string())) {
                        if self.rexx.rexx.IsRexxMsg(&command) {
                            // SAFETY: the message came from a running ARexx
                            // program and is replied only below.
                            unsafe { v45.SetRexxVarFromMsg(c"RC2", command.as_raw().as_ptr(), value.as_c_str()) };
                        }
                    }
                    command.reply(error.rc, error.rc2, None);
                }
            }
        }
        count
    }

    /// Serves commands until `done` holds for `app` after one, or Ctrl-C.
    /// Returns false for Ctrl-C.
    pub fn run<C: Commands>(&self, app: &mut C, done: impl Fn(&C) -> bool) -> bool {
        while !done(app) {
            if self.wait(CTRL_C) & CTRL_C != 0 {
                return false;
            }
            self.dispatch(app);
        }
        true
    }
}
