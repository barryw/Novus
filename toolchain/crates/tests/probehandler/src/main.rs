//! The handler `handlerprobe` drives. The process name the probe gives it
//! picks what it runs: a name starting `serve` answers raw packets through
//! `handler::serve`; one starting `sys` is a handler on `amiga_sys` alone;
//! any other runs a `FileSystem` with the volume `HProbe` through
//! `handler::run`. The first and last panic on request, so that the probe
//! can see what a client meets when a handler's program ends while it serves.

use amiga_core::handler::{self, Entry, Error, FileSystem, OpenMode, Request};
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::CStr;

/// A packet type no DOS action uses: the raw handler panics answering it.
const PANIC: i32 = 0x7f00;
/// What the raw handler answers `ACTION_LOCATE_OBJECT` with. Clients only
/// hand it back.
const LOCK: i32 = 0x1234;

struct Target;

impl FileSystem for Target {
    type File = ();

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Target)
    }

    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        if handler::same_name(path, "panic") {
            panic!("probehandler: examine panicked as asked");
        }
        Err(Error::OBJECT_NOT_FOUND)
    }

    fn open(&mut self, _path: &str, _mode: OpenMode) -> Result<(), Error> {
        Err(Error::OBJECT_NOT_FOUND)
    }
}

fn raw(request: Request) -> (i32, i32) {
    match request.action {
        PANIC => panic!("probehandler: a raw packet panicked as asked"),
        action if action == t::ACTION_LOCATE_OBJECT as i32 => (LOCK, 0),
        action if action == t::ACTION_FREE_LOCK as i32 => (t::DOSTRUE, 0),
        _ => (0, t::ERROR_ACTION_NOT_KNOWN as i32),
    }
}

/// A handler on `amiga_sys` alone: it takes the startup packet, connects the
/// node to its port, and refuses every packet until `ACTION_DIE`.
fn sys_handler() {
    let Some(dos) = amiga_core::Dos::startup() else { return };
    let base = dos.raw();
    // SAFETY: DOS, or the probe as DOS does, started this process for a node
    // and sends it packets alone. The startup packet's third argument is the
    // node, which outlives the handler.
    unsafe {
        let startup = dos::take_startup_packet(base);
        let node = (((*startup).dp_Arg3 as u32) << 2) as usize as *mut t::DeviceNode;
        let process = exec::FindTask(exec_base(), std::ptr::null()).cast::<t::Process>();
        (*node).dn_Task = &raw mut (*process).pr_MsgPort;
        dos::ReplyPkt(base, startup, t::DOSTRUE, 0);
        loop {
            let packet = dos::WaitPkt(base);
            if packet.is_null() {
                continue;
            }
            if (*packet).dp_Type == t::ACTION_DIE as i32 {
                (*node).dn_Task = std::ptr::null_mut();
                dos::ReplyPkt(base, packet, t::DOSTRUE, 0);
                return;
            }
            dos::ReplyPkt(base, packet, 0, t::ERROR_ACTION_NOT_KNOWN as i32);
        }
    }
}

fn main() {
    // SAFETY: a process's name lives as long as the process.
    let name = unsafe { CStr::from_ptr((*exec::FindTask(exec_base(), std::ptr::null())).tc_Node.ln_Name) };
    if name.to_bytes().starts_with(b"sys") {
        sys_handler();
    } else if name.to_bytes().starts_with(b"serve") {
        let _ = handler::serve(raw);
    } else {
        let _ = handler::run::<Target>(Some("HProbe"));
    }
}
