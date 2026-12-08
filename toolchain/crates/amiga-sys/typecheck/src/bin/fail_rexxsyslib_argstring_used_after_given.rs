//@ fail: use of moved value: `command`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib, port: &Port<'_>) {
    let mut message = rexx.CreateRexxMsg(port, None, None).unwrap();
    let command = rexx.CreateArgstring(b"quit").unwrap();
    message.set_arg(0, Some(command));
    rexx.DeleteArgstring(command);
}
fn main() {}
