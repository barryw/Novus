//! Reports CPU exceptions that would otherwise end in a Guru.
//!
//! The startup object captures the machine state and calls [`report`] on a clean stack.
//! Addresses are printed as hunk offsets because AmigaDOS loads hunks anywhere.

use crate::io::{self, Write};
use crate::iter;
use crate::ptr::{with_exposed_provenance, with_exposed_provenance_mut};
use crate::sync::atomic::{Atomic, AtomicU32, Ordering};
use crate::sys::pal::syscall as sys;
use crate::sys::stdio::Stderr;

const MAX_HUNKS: usize = 64;
const MAX_FRAMES: usize = 24;
const STACK_WORDS: usize = 256;
const STACK_GUARD: u32 = 0xDEAD_C0DE;
const STACK_GUARD_LONGS: usize = 16;
const TC_TRAP_CODE: usize = 50;
const TC_SP_LOWER: usize = 58;
const TC_SP_UPPER: usize = 62;

static STACK_OVERFLOW_REPORTED: Atomic<u32> = AtomicU32::new(0);

/// Matches the `CRASH_*` layout in the startup object.
#[repr(C)]
pub struct CrashInfo {
    trap: u32,
    pc: u32,
    fault: u32,
    registers: [u32; 16],
    sr: u16,
    format: u16,
    stack_count: u32,
    stack: [u32; STACK_WORDS],
}

unsafe extern "C" {
    fn _start();
    static mut __amiga_crash_hook: Option<unsafe extern "C" fn(*const CrashInfo)>;
    fn __amiga_trap_handler();
}

fn stack_base() -> usize {
    // SAFETY: FindTask(NULL) returns this task, whose stack bounds exec maintains.
    unsafe { with_exposed_provenance::<u32>(sys::find_task(0) as usize + TC_SP_LOWER).read() as usize }
}

fn stack_guard_damaged() -> bool {
    let base = stack_base();
    // SAFETY: startup filled these words at the low end of this task's allocated stack.
    (0..STACK_GUARD_LONGS).any(|index| unsafe {
        with_exposed_provenance::<u32>(base + index * 4).read_volatile() != STACK_GUARD
    })
}

/// Reports an overflow at most once. It cannot be caught when it happens because
/// the 68020 has no stack limit and AmigaOS does not map a guard page.
pub(crate) fn check_stack(stack_pointer_below_base: bool) {
    if (stack_pointer_below_base || stack_guard_damaged())
        && STACK_OVERFLOW_REPORTED.swap(1, Ordering::AcqRel) == 0
    {
        let mut output = Stderr::new();
        let _ = output.write_all(b"\n*** Stack overflow in thread ");
        let _ = output.write_all(crate::sys::thread::current_name());
        let _ = output.write_all(b": it used more than its stack. Memory may be corrupted.\n");
    }
}

/// Gives a new thread a stack guard and, unless a debugger owns the main thread's
/// traps, the crash handler.
pub(crate) unsafe fn prepare_thread(task: u32, main: u32) {
    // SAFETY: `task` is the running thread, and its stack's low end is unused so far.
    unsafe {
        let base = with_exposed_provenance::<u32>(task as usize + TC_SP_LOWER).read() as usize;
        for index in 0..STACK_GUARD_LONGS {
            with_exposed_provenance_mut::<u32>(base + index * 4).write_volatile(STACK_GUARD);
        }
        let handler = __amiga_trap_handler as unsafe extern "C" fn() as usize as u32;
        if main != 0 && with_exposed_provenance::<u32>(main as usize + TC_TRAP_CODE).read() == handler {
            with_exposed_provenance_mut::<u32>(task as usize + TC_TRAP_CODE).write(handler);
        }
    }
}

pub(super) fn install() {
    // SAFETY: the startup object owns this slot and reads it only after a CPU exception.
    unsafe { __amiga_crash_hook = Some(report) };
}

struct Hunk {
    start: u32,
    size: u32,
}

/// Walks this program's segment list, whose first segment begins just before `_start`.
fn hunks() -> impl Iterator<Item = Hunk> {
    let mut segment = _start as unsafe extern "C" fn() as usize as u32 - 4;
    iter::from_fn(move || {
        if segment == 0 {
            return None;
        }
        // SAFETY: AmigaDOS stores the allocation size and next-segment BPTR at these offsets.
        let (size, next) = unsafe {
            (
                with_exposed_provenance::<u32>(segment as usize - 4).read(),
                with_exposed_provenance::<u32>(segment as usize).read(),
            )
        };
        let hunk = Hunk { start: segment + 4, size: size.saturating_sub(8) };
        segment = next << 2;
        Some(hunk)
    })
    .take(MAX_HUNKS)
}

pub(crate) fn locate(address: u32) -> Option<(usize, u32)> {
    hunks().enumerate().find_map(|(index, hunk)| {
        let offset = address.wrapping_sub(hunk.start);
        (offset < hunk.size).then_some((index, offset))
    })
}

/// A saved value is a likely return address only if a call instruction precedes it.
fn follows_call(address: u32, code: &Hunk) -> bool {
    let offset = address.wrapping_sub(code.start);
    if address & 1 != 0 || offset > code.size {
        return false;
    }
    let word = |back: u32| {
        // SAFETY: the address stays inside this program's loaded code hunk.
        (offset >= back)
            .then(|| unsafe { with_exposed_provenance::<u16>((address - back) as usize).read() })
    };
    matches!(word(2), Some(0x4E90..=0x4E97))
        || word(2).is_some_and(|op| op & 0xFF00 == 0x6100 && !matches!(op & 0xFF, 0 | 0xFF))
        || matches!(word(4), Some(0x6100 | 0x4EA8..=0x4EB8 | 0x4EBA | 0x4EBB))
        || matches!(word(6), Some(0x61FF | 0x4EB0..=0x4EB7 | 0x4EB9 | 0x4EBB))
}

/// Best-effort live trace for AmigaOS, which has no unwind table in Hunk files.
/// Only return addresses preceded by a call in this program's code hunk qualify.
pub(crate) fn capture_callers(mut callback: impl FnMut(u32, usize) -> bool) {
    let marker = 0u32;
    let start = ((&marker as *const u32).addr() + 3) & !3;
    let task = unsafe { sys::find_task(0) } as usize;
    // SAFETY: FindTask(NULL) returns the running task and Exec maintains its stack bounds.
    let (lower, upper) = unsafe {
        (
            with_exposed_provenance::<u32>(task + TC_SP_LOWER).read() as usize,
            with_exposed_provenance::<u32>(task + TC_SP_UPPER).read() as usize,
        )
    };
    if start < lower || start >= upper {
        return;
    }
    let Some(code) = hunks().next() else { return };
    let end = upper.saturating_sub(3).min(start.saturating_add(32 * 1024));
    let mut count = 0;
    for slot in (start..end).step_by(4) {
        // SAFETY: the aligned slot is inside the current task's live stack.
        let address = unsafe { with_exposed_provenance::<u32>(slot).read() };
        if follows_call(address, &code) {
            count += 1;
            if !callback(address, slot) || count == MAX_FRAMES {
                break;
            }
        }
    }
}

fn describe(trap: u32) -> &'static str {
    match trap {
        2 => "bus error",
        3 => "address error",
        4 => "illegal instruction",
        5 => "division by zero",
        6 => "CHK instruction",
        7 => "TRAPV instruction",
        8 => "privilege violation",
        9 => "trace",
        10 => "unimplemented line-A instruction",
        11 => "unimplemented line-F instruction",
        13 => "coprocessor protocol violation",
        14 => "format error",
        32..=47 => "TRAP instruction",
        48..=54 => "floating-point exception",
        55..=57 => "MMU exception",
        _ => "CPU exception",
    }
}

fn write_address(out: &mut impl Write, address: u32) -> io::Result<()> {
    match locate(address) {
        Some((hunk, offset)) => writeln!(out, "${address:08X} hunk {hunk}+${offset:08X}"),
        None => writeln!(out, "${address:08X} outside program"),
    }
}

fn write_report(out: &mut impl Write, info: &CrashInfo) -> io::Result<()> {
    writeln!(out, "\n*** Program crashed: {} (exception {})", describe(info.trap), info.trap)?;
    out.write_all(b"Thread: ")?;
    out.write_all(crate::sys::thread::current_name())?;
    writeln!(out)?;
    write!(out, "PC ")?;
    write_address(out, info.pc)?;
    if info.fault != 0 {
        write!(out, "Fault address ")?;
        write_address(out, info.fault)?;
    }
    writeln!(out, "SR ${:04X}", info.sr)?;
    for (index, value) in info.registers.iter().enumerate() {
        let (kind, number) = if index < 8 { ('D', index) } else { ('A', index - 8) };
        let separator = if index % 4 == 3 { "\n" } else { " " };
        write!(out, "{kind}{number} ${value:08X}{separator}")?;
    }

    writeln!(out, "Likely callers:")?;
    if let Some(code) = hunks().next() {
        let count = (info.stack_count as usize).min(STACK_WORDS);
        let callers = info.stack[..count].iter().filter(|&&value| follows_call(value, &code));
        for &caller in callers.take(MAX_FRAMES) {
            write!(out, "  ")?;
            write_address(out, caller)?;
        }
    }

    write!(out, "Hunks:")?;
    for (index, hunk) in hunks().enumerate() {
        write!(out, " {index}=${:08X}", hunk.size)?;
    }
    writeln!(out)
}

/// `info` is null when another thread crashed first and its report is the one kept.
unsafe extern "C" fn report(info: *const CrashInfo) {
    // SAFETY: the startup object passes its static capture or null.
    if let Some(info) = unsafe { info.as_ref() } {
        let _ = write_report(&mut Stderr::new(), info);
        check_stack((info.registers[15] as usize) < stack_base());
    }
    crate::sys::thread::after_crash();
}
