//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(cx: &Commodities, exec: &Exec, name: *const u8) {
    let broker = cx.CxBroker(NewBroker { nb_Name: name, nb_Title: c"Example", nb_Descr: c"An example", nb_Unique: 0, nb_Flags: 0, nb_Pri: 0, nb_Port: exec.CreateMsgPort() });
}
fn main() {}
