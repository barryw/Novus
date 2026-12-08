//@ fail: cannot move out of `command` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

fn check(port: &Port<'_>) {
    let Some(Arrived::Command(command)) = port.GetMsg() else { return };
    let text = command.arg(0).unwrap();
    command.reply(0, 0, None);
    let first = text[0];
}
fn main() {}
