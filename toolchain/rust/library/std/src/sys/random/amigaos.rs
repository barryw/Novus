use crate::arch::asm;
use crate::ptr;
use crate::sys::pal::syscall::{self as sys, addr};

fn try_fill_bytes(bytes: &mut [u8]) -> Result<(), &'static str> {
    if bytes.is_empty() {
        return Ok(());
    }
    let library = unsafe { sys::open_library(addr(c"novusrng.library".as_ptr()), 1) };
    if library == 0 {
        return Err("novusrng.library unavailable");
    }
    let status: u32;
    // SAFETY: the library is open and FillRandom accepts a writable buffer in
    // a0, its 32-bit length in d0, and the library base in a6.
    unsafe {
        asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-30, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) library,
            in("a0") addr(bytes.as_mut_ptr()),
            inlateout("d0") bytes.len() as u32 => status,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
        sys::close_library(library);
    }
    match status {
        0 => Ok(()),
        1 => Err("novusrng.library rejected random request"),
        2 => Err("Miggy1200 entropy unavailable: Wi-Fi RF is stopped"),
        3 => Err("Miggy1200 entropy hardware unavailable"),
        4 => Err("Miggy1200 firmware lacks entropy support"),
        5 => Err("Miggy1200 entropy mailbox busy"),
        6 => Err("Miggy1200 entropy request timed out"),
        7 => Err("Miggy1200 entropy firmware reply malformed"),
        8 => Err("novusrng.library could not allocate memory"),
        _ => Err("novusrng.library returned an unknown error"),
    }
}

pub fn fill_bytes(bytes: &mut [u8]) {
    if let Err(message) = try_fill_bytes(bytes) {
        bytes.fill(0);
        panic!("{message}");
    }
}

pub fn hashmap_random_keys() -> (u64, u64) {
    let mut bytes = [0u8; 16];
    if try_fill_bytes(&mut bytes).is_ok() {
        return (
            u64::from_ne_bytes(bytes[..8].try_into().unwrap()),
            u64::from_ne_bytes(bytes[8..].try_into().unwrap()),
        );
    }
    // HashMap remains usable without the optional Miggy1200 entropy provider.
    let stack = 0u8;
    let heap = Box::new(0u8);
    (
        ptr::from_ref(&stack).addr() as u64,
        ptr::from_ref(&*heap).addr() as u64,
    )
}
