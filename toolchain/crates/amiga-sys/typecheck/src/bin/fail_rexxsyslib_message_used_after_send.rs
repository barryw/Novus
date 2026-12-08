//@ fail: borrow of moved value: `message`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib, port: &Port<'_>) {
    let mut message = rexx.CreateRexxMsg(port, None, None).unwrap();
    message.set_arg(0, rexx.CreateArgstring(b"quit"));
    let _ = port.PutMsg(c"EXAMPLE", message);
    message.set_action(t::RXCOMM);
}
fn main() {}
