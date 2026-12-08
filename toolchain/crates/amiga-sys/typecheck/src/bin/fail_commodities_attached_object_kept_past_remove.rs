//@ fail: cannot borrow `broker` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(cx: &Commodities, exec: &Exec) {
    let mut broker = cx.CxBroker(NewBroker { nb_Name: c"Example", nb_Title: c"Example", nb_Descr: c"An example", nb_Unique: 0, nb_Flags: 0, nb_Pri: 0, nb_Port: exec.CreateMsgPort() }).unwrap();
    let handle = cx.AttachCxObj(&broker, CxFilter(cx, Some(c"ctrl alt e")).unwrap());
    let filter = broker.attached(handle).unwrap();
    drop(cx.RemoveCxObj(&mut broker, handle));
    cx.CxObjError(filter);
}
fn main() {}
