#![feature(asm_experimental_arch)]

use amiga_core::Library;
use amiga_sys::{exec, exec_base, intuition, types as t};
use std::ffi::CString;

fn check(path: &str, mode: &str) -> Result<(), String> {
    let path = CString::new(path).map_err(|_| "invalid class path")?;
    let library = Library::open(&path, 1).ok_or("cannot open class library")?;
    let class: u32;
    unsafe {
        core::arch::asm!(
            "move.l %a6,-(%sp)",
            "move.l {base},%a6",
            "jsr (-30,%a6)",
            "move.l (%sp)+,%a6",
            base = in(reg) library.raw() as u32,
            lateout("d0") class,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
    if class == 0 {
        return Err("class vector returned null".into());
    }
    if mode == "method" {
        let mut message = [0x8000_4d47u32];
        let entry = unsafe { (*(class as *const t::IClass)).cl_Dispatcher.h_Entry }
            .ok_or("class dispatcher missing")? as u32;
        let value: u32;
        unsafe {
            core::arch::asm!(
                "jsr (%a3)",
                in("a0") class,
                in("a1") message.as_mut_ptr() as u32,
                in("a2") 0u32,
                in("a3") entry,
                lateout("d0") value,
                lateout("d1") _,
            );
        }
        return if value == 42 {
            Ok(())
        } else {
            Err(format!("class dispatcher returned {value}"))
        };
    }
    let intuition =
        unsafe { exec::OpenLibrary(exec_base(), c"intuition.library".as_ptr().cast(), 37) };
    if intuition.is_null() {
        return Err("intuition.library unavailable".into());
    }
    let tags = [t::TagItem {
        ti_Tag: t::TAG_DONE,
        ti_Data: 0,
    }];
    let object = unsafe {
        intuition::NewObjectA(
            intuition.cast(),
            class as *mut t::IClass,
            core::ptr::null(),
            tags.as_ptr(),
        )
    };
    if object.is_null() {
        unsafe { exec::CloseLibrary(exec_base(), intuition) };
        return Err("NewObjectA rejected class".into());
    }
    let mut message = [0x8000_4d47u32];
    let value = unsafe { amiga_sys::alib::DoMethodA(object.cast(), message.as_mut_ptr().cast()) };
    unsafe {
        intuition::DisposeObject(intuition.cast(), object);
        exec::CloseLibrary(exec_base(), intuition);
    }
    if value != 42 {
        return Err(format!("class dispatcher returned {value}"));
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, path, mode] = args.as_slice() else {
        println!("FAIL classprobe arguments");
        return;
    };
    match check(path, mode) {
        Ok(()) => println!("PASS class library and dispatcher"),
        Err(error) => println!("FAIL class: {error}"),
    }
}
