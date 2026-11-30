#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec;
use amiga_runtime as _;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    amiga_runtime::init();
    let Some(dos) = amiga_core::Dos::startup() else {
        return 20;
    };
    let first = vec![1u8; 4096];
    let second = vec![2u8; 8192];
    drop(first);
    let third = vec![3u8; 128];
    if second[8191] != 2 || third[127] != 3 {
        return 10;
    }
    if dos.args().starts_with(b"panic") {
        core::mem::forget(second);
        core::mem::forget(third);
        panic!("runtimecheck");
    }
    // SAFETY: DOS owns the base and format; one promoted LONG argument is live through the call.
    let printed = unsafe { amiga_sys::Printf(dos.raw(), c"varargs %ld\n".as_ptr().cast(), &[42]) };
    if printed != 11 {
        return 10;
    }
    // SAFETY: TAG_DONE terminates the variadic tag words; DOS owns the returned object.
    let fib = unsafe {
        amiga_sys::AllocDosObjectTags(
            dos.raw(),
            amiga_sys::constants::DOS_FIB,
            &[amiga_sys::constants::TAG_DONE, 0],
        )
    };
    if fib.is_null() {
        return 10;
    }
    // SAFETY: fib came from AllocDosObjectTags with the same DOS object type.
    unsafe { amiga_sys::FreeDosObject(dos.raw(), amiga_sys::constants::DOS_FIB, fib) };
    // SAFETY: FastRand accepts any ULONG and has no external state.
    let random = unsafe { amiga_sys::alib::FastRand(42) };
    if random != unsafe { amiga_sys::alib::FastRand(42) } {
        return 10;
    }
    dos.print(b"runtimecheck ok\n");
    0
}
