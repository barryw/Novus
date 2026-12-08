//@ fail: borrow of moved value: `signal`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(cx: &Commodities, exec: &Exec) {
    let signal = exec.AllocSignal(-1).unwrap();
    let signaller = CxSignal(cx, signal);
    let mask = signal.mask();
}
fn main() {}
