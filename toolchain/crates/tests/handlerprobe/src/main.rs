use amiga_core::Dos;
use amiga_sys::{dos, types as t};
use std::ffi::CString;

fn main() {
    let Some(dos) = Dos::startup() else { println!("FAIL handler DOS"); return; };
    let path = std::env::args().nth(1).unwrap_or_else(|| "SYS:L/handler-stub".into());
    let path = CString::new(path).expect("handler path contains NUL");
    // SAFETY: the segment remains loaded while the new process serves packets.
    let segment = unsafe { dos::LoadSeg(dos.raw(), path.as_ptr().cast()) };
    if segment.is_null() { println!("FAIL handler LoadSeg"); return; }
    // SAFETY: CreateProc takes the live segment and initializes a DOS process.
    let port = unsafe { dos::CreateProc(dos.raw(), c"stub handler".as_ptr().cast(), 0, segment, 8192) };
    if port.is_null() { println!("FAIL handler CreateProc"); return; }

    // Disposable test node: only dol_Task is used by the stub on startup.
    let mut node: t::DosList = unsafe { core::mem::zeroed() };
    let node_bptr = ((&raw mut node as usize) >> 2) as i32;
    // SAFETY: node lives through the synchronous startup packet.
    let started = unsafe { dos::DoPkt(dos.raw(), port, t::ACTION_STARTUP as i32, 0, 0, node_bptr, 0, 0) };
    if started == 0 || node.dol_Task != port { println!("FAIL handler startup"); return; }
    // SAFETY: the live handler replies to unknown commands without dereferencing arguments.
    let unknown = unsafe { dos::DoPkt(dos.raw(), port, 0x7fff, 0, 0, 0, 0, 0) };
    let error = unsafe { dos::IoErr(dos.raw()) };
    if unknown != 0 || error != t::ERROR_ACTION_NOT_KNOWN as i32 {
        println!("FAIL handler unknown {unknown} {error}"); return;
    }
    // SAFETY: ACTION_DIE tells the handler to reply, then exit.
    let stopped = unsafe { dos::DoPkt(dos.raw(), port, t::ACTION_DIE as i32, 0, 0, 0, 0, 0) };
    if stopped == 0 { println!("FAIL handler stop"); return; }
    println!("PASS DOS handler startup, dispatch, and stop");
}
