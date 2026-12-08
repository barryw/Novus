//@ fail: borrow of moved value: `sender`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(cx: &Commodities, exec: &Exec) {
    let broker = cx.CxBroker(NewBroker { nb_Name: c"Example", nb_Title: c"Example", nb_Descr: c"An example", nb_Unique: 0, nb_Flags: 0, nb_Pri: 0, nb_Port: exec.CreateMsgPort() }).unwrap();
    let filter = CxFilter(cx, Some(c"ctrl alt e")).unwrap();
    let sender = CxSender(cx, &broker, 1).unwrap();
    cx.AttachCxObj(&filter, sender);
    cx.ActivateCxObj(&sender, false);
}
fn main() {}
