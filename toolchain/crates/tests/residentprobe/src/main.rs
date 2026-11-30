#![feature(asm_experimental_arch)]

use amiga_core::{IoDevice, Library};
use amiga_sys::types as t;
use core::ptr::null_mut;
use std::ffi::CString;

fn main() {
    let mut paths = std::env::args().skip(1);
    let library_path = CString::new(paths.next().unwrap_or("SYS:Libs/library-stub.library".into())).unwrap();
    let device_path = CString::new(paths.next().unwrap_or("SYS:Devs/device-stub.device".into())).unwrap();
    let test_extra_vector = paths.next().as_deref() == Some("extra");
    let library = Library::open(&library_path, 1);
    let Some(library) = library else { println!("FAIL library open"); return; };
    let value: u32;
    // SAFETY: library-stub exports a no-argument u32 vector at LVO -30.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-30, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) library.raw() as u32,
            lateout("d0") value,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
    if value != 42 { println!("FAIL library vector {value}"); return; }
    if test_extra_vector {
        let sum: u32;
        // SAFETY: fixture resident.s maps LVO -36 to rust_library_add(D0, D1).
        unsafe {
            core::arch::asm!(
                "move.l %a6, -(%sp)",
                "move.l {base}, %a6",
                "move.l #5, %d0",
                "move.l #3, %d1",
                "jsr (-36, %a6)",
                "move.l (%sp)+, %a6",
                base = in(reg) library.raw() as u32,
                lateout("d0") sum,
                lateout("d1") _,
                lateout("a0") _,
                lateout("a1") _,
            );
        }
        if sum != 8 { println!("FAIL extra library vector {sum}"); return; }
    }
    drop(library);

    let Some(mut device) = IoDevice::open(&device_path, 0) else {
        println!("FAIL device open"); return;
    };
    // SAFETY: CMD_RESET has no data buffer and completes synchronously.
    let (reset, _) = unsafe { device.do_io(t::CMD_RESET, null_mut(), 0, 0) };
    if reset != 0 { println!("FAIL device reset {reset}"); return; }
    // SAFETY: stub does not touch the data pointer for unsupported commands.
    let (error, _) = unsafe { device.do_io(t::CMD_READ, null_mut(), 0, 0) };
    if error != t::IOERR_NOCMD as i8 { println!("FAIL device I/O {error}"); return; }
    drop(device);
    if IoDevice::open(&device_path, 1).is_some() {
        println!("FAIL unsupported device unit"); return;
    }
    println!("PASS resident library and device");
}
