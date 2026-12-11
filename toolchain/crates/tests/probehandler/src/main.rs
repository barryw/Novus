//! The handler `handlerprobe` drives. The process name the probe gives it
//! picks what it runs: a name starting `serve` answers raw packets through
//! `handler::serve`; any other runs a `FileSystem` with the volume `HProbe`
//! through `handler::run`. Both panic on request, so that the probe can see
//! what a client meets when a handler's program ends while it serves.

use amiga_core::handler::{self, Entry, Error, FileSystem, OpenMode, Request};
use amiga_sys::{exec, exec_base, types as t};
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

fn main() {
    // SAFETY: a process's name lives as long as the process.
    let name = unsafe { CStr::from_ptr((*exec::FindTask(exec_base(), std::ptr::null())).tc_Node.ln_Name) };
    let _ = if name.to_bytes().starts_with(b"serve") {
        handler::serve(raw)
    } else {
        handler::run::<Target>(Some("HProbe"))
    };
}
