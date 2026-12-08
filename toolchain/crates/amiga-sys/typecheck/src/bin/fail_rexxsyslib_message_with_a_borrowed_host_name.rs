//@ fail: borrowed value does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(rexx: &Rexxsyslib, port: &Port<'_>) {
    let name = std::ffi::CString::new("EXAMPLE").unwrap();
    let message = rexx.CreateRexxMsg(port, None, Some(&name));
}
fn main() {}
