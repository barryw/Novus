//@ fail: cannot return value referencing local variable `rexx`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(exec: &'static Exec) -> Port<'static> {
    let rexx = Rexxsyslib::open(36).unwrap();
    Port::new(&rexx, exec.CreateMsgPort().unwrap(), None).unwrap()
}
fn main() {}
