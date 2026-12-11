//! Misbehaves on request so `launchprobe` can check the resulting diagnostics.
//! The mode is the first argument, or the name of the selected Workbench icon.

#![feature(asm_experimental_arch)]

use amiga::prelude::*;
use amiga::sys::{exec, exec_base};
use std::arch::asm;
use std::path::Path;
use std::ptr::{null, with_exposed_provenance_mut};
use std::{env, process};

unsafe extern "C" {
    static __amiga_stack_base: u32;
}

#[inline(never)]
fn illegal_instruction() {
    // SAFETY: the instruction traps, and the test expects the program to end here.
    unsafe { asm!(".short 0x4afc") };
}

#[inline(never)]
fn divide_by_zero() {
    // SAFETY: `divu.w #0, %d0` traps, and the test expects the program to end here.
    unsafe { asm!(".short 0x80fc, 0x0000", out("d0") _) };
}

/// Traps with `base` in A6, as a crash inside a library call leaves it.
#[inline(never)]
fn illegal_with_base(base: u32) -> ! {
    // SAFETY: the instruction traps, and the test expects the program to end here.
    unsafe { asm!("move.l {base}, %a6", ".short 0x4afc", base = in(reg) base, options(noreturn)) }
}

/// A library node exec does not list, as one expunged leaves its base behind.
#[repr(C, align(4))]
struct GoneLibrary {
    succ: u32,
    pred: u32,
    kind: u8,
    pri: i8,
    name: *const u8,
    rest: [u8; 24],
}

static GONE_NAME: &[u8] = b"novus-gone.library\0";

/// Traps inside a call to a library that is no longer listed, as a close
/// after one close too many does once the library has been expunged.
fn crash_in_unlisted_library() -> ! {
    let gone = Box::new(GoneLibrary { succ: 0, pred: 0, kind: 9, pri: 0, name: GONE_NAME.as_ptr(), rest: [0; 24] });
    illegal_with_base(Box::into_raw(gone).addr() as u32)
}

/// Some 68020-compatible cores execute from odd addresses instead of raising an
/// address error. Read from either alignment, every word here traps immediately.
static TRAP_PAD: [u16; 8] = [0x4AFC; 8];

#[inline(never)]
fn jump_to_odd_address() -> ! {
    let target = TRAP_PAD.as_ptr().addr() as u32 + 5;
    // SAFETY: `jmp (%a0)` lands inside the pad, which ends the program on any CPU.
    unsafe { asm!(".short 0x4ed0", in("a0") target, options(noreturn)) }
}

/// Damages the guard at the stack's low end, as a real overflow would, without
/// writing past the allocation.
fn damage_stack_guard() {
    // SAFETY: the startup code allocated this address as the lowest stack word.
    unsafe { with_exposed_provenance_mut::<u32>(__amiga_stack_base as usize).write_volatile(0) };
}

fn fail_with_open_window(fail: impl FnOnce()) -> Result<(), AmigaError> {
    let exec = Exec::attach()?;
    let intuition = Intuition::open(&exec)?;
    let _window = intuition.window("crashapp window").size(200, 80).open()?;
    println!("window open");
    fail();
    Ok(())
}

/// Lets the probe confirm that crashes will be caught before it causes any.
fn report_trap_handler() {
    let base = exec_base();
    // SAFETY: FindTask(NULL) returns this task, and TypeOfMem accepts any address.
    let installed = unsafe {
        let handler = (*exec::FindTask(base, null())).tc_TrapCode;
        handler != (*base).TaskTrapCode && exec::TypeOfMem(base, handler.cast()) != 0
    };
    println!("trap handler {}", if installed { "installed" } else { "missing" });
}

fn main() -> Result<(), AmigaError> {
    let argument = env::args().nth(1).unwrap_or_default();
    let mode = Path::new(&argument).file_name().and_then(|name| name.to_str()).unwrap_or("");
    println!("crashapp running");
    match mode {
        "print" => {}
        "handler" => report_trap_handler(),
        "panic" => panic!("deliberate panic"),
        "illegal" => illegal_instruction(),
        "divide" => divide_by_zero(),
        "library" => {
            // SAFETY: the name is NUL-terminated; the program ends at the trap.
            let dos = unsafe { exec::OpenLibrary(exec_base(), c"dos.library".as_ptr().cast(), 37) };
            illegal_with_base(dos.addr() as u32)
        }
        "unlisted-library" => crash_in_unlisted_library(),
        "odd" => jump_to_odd_address(),
        "overflow" => damage_stack_guard(),
        "window-panic" => fail_with_open_window(|| panic!("deliberate window panic"))?,
        "window-crash" => fail_with_open_window(illegal_instruction)?,
        other => {
            eprintln!("unknown mode {other:?}");
            process::exit(5);
        }
    }
    Ok(())
}
