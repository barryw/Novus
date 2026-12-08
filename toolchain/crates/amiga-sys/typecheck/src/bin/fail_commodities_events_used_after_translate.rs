//@ fail: borrow of moved value: `events`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(cx: &Commodities) {
    let events = InvertString(cx, c"hello", None).unwrap();
    let translator = CxTranslate(cx, Some(events)).unwrap();
    cx.AddIEvents(&events);
}
fn main() {}
