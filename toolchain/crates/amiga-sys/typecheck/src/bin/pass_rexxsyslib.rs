//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

use amiga_sys::rexxsyslib::{Argstring, BaseLock};

fn strings(rexx: &Rexxsyslib) -> Option<usize> {
    let command: Argstring<'_> = rexx.CreateArgstring(b"say 'hello'")?;
    let length: u32 = rexx.LengthArgstring(&command);
    let bytes: &[u8] = command.as_bytes();
    let total = length as usize + bytes.len();
    let raw: NonNull<u8> = command.as_raw();
    rexx.DeleteArgstring(command);
    let kept: NonNull<u8> = rexx.CreateArgstring(&[0, 1, 2])?.into_raw();
    // SAFETY: compile-only.
    drop(unsafe { Argstring::from_raw(rexx, kept) });
    Some(total)
}

fn locked(rexx: &Rexxsyslib) {
    // SAFETY: compile-only.
    let lock: BaseLock<'_> = unsafe { rexx.LockRexxBase() };
    rexx.UnlockRexxBase(lock);
    // Released when dropped.
    // SAFETY: compile-only.
    drop(unsafe { rexx.LockRexxBase() });
}

fn messages(rexx: &Rexxsyslib, port: NonNull<t::MsgPort>) {
    // SAFETY: compile-only.
    unsafe {
        if let Some(message) = rexx.CreateRexxMsg(port, None, c"REXX") {
            let _: bool = rexx.FillRexxMsg(message, 1, 0) && rexx.IsRexxMsg(message);
            rexx.ClearRexxMsg(message, 1);
            rexx.DeleteRexxMsg(message);
        }
    }
}

fn main() {
    let _ = (strings as fn(_) -> _, locked as fn(_), messages as fn(_, _));
}
