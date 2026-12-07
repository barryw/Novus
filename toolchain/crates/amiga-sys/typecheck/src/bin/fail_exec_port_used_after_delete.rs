//@ fail: borrow of moved value: `port`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let port = exec.CreateMsgPort().unwrap();
    exec.DeleteMsgPort(port);
    let _ = exec.GetMsg(&port);
}
fn main() {}
