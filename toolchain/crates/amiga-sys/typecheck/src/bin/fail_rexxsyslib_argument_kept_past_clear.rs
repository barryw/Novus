//@ fail: cannot borrow `message` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib, port: &Port<'_>) {
    let mut message = rexx.CreateRexxMsg(port, None, None).unwrap();
    rexx.FillRexxMsg(&mut message, &[c"quit"]);
    let command = message.arg(0).unwrap();
    rexx.ClearRexxMsg(&mut message, 1);
    let first = command[0];
}
fn main() {}
