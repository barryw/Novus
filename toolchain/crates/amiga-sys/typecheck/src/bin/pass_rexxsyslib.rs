//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn strings(rexx: &Rexxsyslib) -> Option<usize> {
    let command: Argstring<'_> = rexx.CreateArgstring(b"say 'hello'")?;
    let length: u32 = rexx.LengthArgstring(&command);
    let bytes: &[u8] = command.as_bytes();
    let total = length as usize + bytes.len();
    let raw: NonNull<u8> = command.as_raw();
    rexx.DeleteArgstring(command);
    // SAFETY: compile-only.
    let kept: NonNull<u8> = unsafe { rexx.CreateArgstring(&[0, 1, 2])?.into_raw() };
    // SAFETY: compile-only.
    let taken: Option<Argstring<'_>> = unsafe { Argstring::from_raw(rexx, kept) };
    Some(total)
}

fn locked(rexx: &Rexxsyslib) {
    // SAFETY: compile-only.
    let lock: Option<BaseLock<'_>> = unsafe { rexx.LockRexxBase() };
    if let Some(lock) = lock {
        rexx.UnlockRexxBase(lock);
    }
    // Released when dropped.
    // SAFETY: compile-only.
    drop(unsafe { rexx.LockRexxBase() });
}

/// An ARexx host and client in one value with one lifetime, that of the
/// library handles an outer frame holds. No field borrows another.
struct Rexx<'l> {
    rexx: &'l Rexxsyslib,
    exec: &'l Exec,
    host: Port<'l>,
    client: Port<'l>,
    sent: usize,
}

impl<'l> Rexx<'l> {
    fn new(rexx: &'l Rexxsyslib, exec: &'l Exec) -> Result<Self, PortError> {
        let host = Port::new(rexx, exec.CreateMsgPort().ok_or(PortError::NoMemory)?, Some(c"EXAMPLE"))?;
        let client = Port::new(rexx, exec.CreateMsgPort().ok_or(PortError::NoMemory)?, None)?;
        Ok(Self { rexx, exec, host, client, sent: 0 })
    }

    fn send(&mut self, port: &core::ffi::CStr, command: &[u8]) -> bool {
        let Some(mut message) = self.rexx.CreateRexxMsg(&self.client, None, Some(c"EXAMPLE")) else { return false };
        message.set_action(t::RXCOMM | t::RXFF_RESULT);
        let set: bool = message.set_arg(0, self.rexx.CreateArgstring(command));
        let sent: Result<(), RexxMsg<'l>> = self.client.PutMsg(port, message);
        self.sent += usize::from(sent.is_ok());
        sent.is_ok()
    }

    fn call(&mut self) -> bool {
        let Some(mut message) = self.rexx.CreateRexxMsg(&self.client, Some(c"rexx"), None) else { return false };
        message.set_action(t::RXFUNC | 1);
        let filled: bool = self.rexx.FillRexxMsg(&mut message, &[c"show", c"ports"]);
        self.rexx.ClearRexxMsg(&mut message, 16);
        self.rexx.DeleteRexxMsg(message);
        filled
    }

    fn next_reply(&mut self) -> Option<(i32, i32, Option<Vec<u8>>)> {
        match self.client.GetMsg()? {
            Arrived::Reply(mut message) => {
                self.sent -= 1;
                let command: Option<&[u8]> = message.arg(0);
                let codes = (message.result1(), message.result2());
                let result: Option<Argstring<'l>> = message.result();
                Some((codes.0, codes.1, result.map(|result| result.as_bytes().to_vec())))
            }
            Arrived::Command(command) => {
                command.reply(t::RC_ERROR as i32, 0, None);
                None
            }
        }
    }

    fn next_request(&mut self) -> Option<Vec<u8>> {
        let Arrived::Command(command) = self.host.GetMsg()? else { return None };
        let from_script: bool = self.rexx.IsRexxMsg(&command);
        let text = command.arg(0).map(<[u8]>::to_vec);
        let made: bool = match (command.action() & t::RXCODEMASK, &text) {
            (t::RXCOMM, Some(text)) => command.reply(0, 0, Some(text)),
            _ => command.reply(t::RC_ERROR as i32, 1, None),
        };
        text
    }

    fn wait(&self) -> t::ULONG {
        self.host.WaitPort();
        self.exec.Wait(self.host.signal_mask() | self.client.signal_mask())
    }
}

fn raw(rexx: &Rexxsyslib, port: &Port<'_>) -> Option<()> {
    let exec_port: NonNull<t::MsgPort> = port.as_raw();
    let message = rexx.CreateRexxMsg(port, None, None)?;
    let pointer: NonNull<t::RexxMsg> = message.as_raw();
    // SAFETY: compile-only.
    let pointer: NonNull<t::RexxMsg> = unsafe { message.into_raw() };
    // SAFETY: compile-only.
    let taken: Option<RexxMsg<'_>> = unsafe { RexxMsg::from_raw(rexx, pointer) };
    if let Some(Arrived::Command(command)) = port.GetMsg() {
        let pointer: NonNull<t::RexxMsg> = command.as_raw();
    }
    Some(())
}

fn main() {
    let _ = (strings as fn(_) -> _, locked as fn(_), raw as fn(_, _) -> _);
    let _ = (Rexx::new as fn(_, _) -> _, Rexx::send as fn(_, _, _) -> _, Rexx::call as fn(_) -> _, Rexx::next_reply as fn(_) -> _, Rexx::next_request as fn(_) -> _, Rexx::wait as fn(_) -> _);
}
