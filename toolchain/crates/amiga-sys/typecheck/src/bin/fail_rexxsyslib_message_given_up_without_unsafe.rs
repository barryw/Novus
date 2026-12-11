//@ fail: call to unsafe function `amiga_sys::rexxsyslib::RexxMsg::<'a>::into_raw` is unsafe
// A message given up is deleted by nothing, not even at exit, so giving it up
// is the caller's promise to delete it.
use amiga_sys::rexxsyslib::Port;
use amiga_sys::{Exec, Rexxsyslib};

fn main() {
    let (Ok(exec), Ok(rexx)) = (Exec::open(37), Rexxsyslib::open(37)) else { return };
    let Some(Ok(port)) = exec.CreateMsgPort().map(|port| Port::new(&rexx, port, None)) else { return };
    let Some(message) = rexx.CreateRexxMsg(&port, None, None) else { return };
    let _ = message.into_raw();
}
