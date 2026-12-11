//! Reports CPU exceptions that would otherwise end in a Guru.
//!
//! The startup object captures the machine state and calls [`report`] on a clean stack.
//! Addresses are printed as hunk offsets because AmigaDOS loads hunks anywhere.

use crate::fs::File;
use crate::io::{self, BufReader, Read, Write};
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
    /// The routine Rust functions call on entry. It raises TRAPV, with the
    /// stack the function needs in D0, when that does not fit the stack.
    fn __amiga_stack_probe();
    fn __amiga_stack_probe_end();
}

const TRAPV: u32 = 7;
/// What the probe routine has pushed when it traps: D0, A0, its return
/// address, and the stack the function needs.
const PROBE_FRAME: u32 = 16;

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

/// Reports an overflow at most once. Rust functions check the stack on
/// entry and never get here; code in other languages can still overflow, and
/// that cannot be caught when it happens because the 68020 has no stack limit
/// and AmigaOS does not map a guard page.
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
    /// Size in the program file, which identifies the build.
    file_size: u32,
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
        let size = size.saturating_sub(8);
        let hunk = Hunk { start: segment + 4, size, file_size: size };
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

/// Reads big-endian values from a Hunk file and skips the blocks nobody needs.
struct HunkFile(BufReader<File>);

impl HunkFile {
    fn long(&mut self) -> Option<u32> {
        let mut bytes = [0; 4];
        self.0.read_exact(&mut bytes).ok()?;
        Some(u32::from_be_bytes(bytes))
    }

    fn skip_longs(&mut self, count: u32) -> Option<()> {
        self.0.seek_relative(i64::from(count) * 4).ok()
    }

    /// Skips `HUNK_RELOC32SHORT`-style word tables, which pad to a longword.
    fn skip_short_relocations(&mut self) -> Option<()> {
        let mut words = 0u32;
        loop {
            let mut bytes = [0; 2];
            self.0.read_exact(&mut bytes).ok()?;
            let count = u32::from(u16::from_be_bytes(bytes));
            words += 1;
            if count == 0 {
                break;
            }
            self.0.seek_relative(i64::from(count + 1) * 2).ok()?;
            words += count + 1;
        }
        self.0.seek_relative(i64::from(words % 2) * 2).ok()
    }
}

/// Scans one Hunk file for the last symbol at or below `offset` in hunk `target`.
fn search(path: &crate::path::Path, target: usize, offset: u32) -> Option<(Vec<u8>, u32)> {
    const TYPE_MASK: u32 = 0x3FFF_FFFF;
    let mut file = HunkFile(BufReader::new(File::open(path).ok()?));
    if file.long()? != 0x3F3 {
        return None;
    }
    loop {
        let length = file.long()?;
        if length == 0 {
            break;
        }
        file.skip_longs(length)?;
    }
    file.long()?;
    let (first, last) = (file.long()?, file.long()?);
    // Offsets from another build would resolve to plausible but wrong names.
    let mut loaded = hunks();
    for _ in first..=last {
        let entry = file.long()?;
        if entry >> 30 == 3 {
            file.long()?;
        }
        if loaded.next()?.file_size != (entry & TYPE_MASK).checked_mul(4)? {
            return None;
        }
    }

    let mut index = 0;
    let mut best: Option<(Vec<u8>, u32)> = None;
    let mut name = Vec::new();
    while let Some(kind) = file.long() {
        match kind & TYPE_MASK {
            // HUNK_CODE, HUNK_DATA, HUNK_DEBUG
            0x3E9 | 0x3EA | 0x3F1 => {
                let length = file.long()?;
                file.skip_longs(length)?;
            }
            // HUNK_BSS
            0x3EB => {
                file.long()?;
            }
            // HUNK_RELOC32, HUNK_RELOC16, HUNK_RELOC8
            0x3EC | 0x3ED | 0x3EE => loop {
                let count = file.long()?;
                if count == 0 {
                    break;
                }
                file.skip_longs(count.checked_add(1)?)?;
            },
            // HUNK_DREL32, HUNK_RELOC32SHORT, HUNK_RELRELOC32
            0x3F7 | 0x3FC | 0x3FD => file.skip_short_relocations()?,
            // HUNK_SYMBOL
            0x3F0 => loop {
                let length = file.long()? & 0x00FF_FFFF;
                if length == 0 {
                    break;
                }
                if index != target {
                    file.skip_longs(length + 1)?;
                    continue;
                }
                name.resize(length as usize * 4, 0);
                file.0.read_exact(&mut name).ok()?;
                let value = file.long()?;
                if value <= offset && best.as_ref().is_none_or(|(_, start)| *start <= value) {
                    let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len());
                    best = Some((name[..end].to_vec(), value));
                }
            },
            // HUNK_END
            0x3F2 => {
                if index == target {
                    break;
                }
                index += 1;
            }
            _ => return None,
        }
    }
    best
}

/// Names the linker symbol that contains `address`, with that symbol's address.
///
/// `amiga-link` writes symbols to `<program>.sym`; a program installed
/// unstripped carries them itself. Nothing is read until a backtrace is
/// printed, and nothing stays in memory afterwards.
pub(crate) fn symbol_name(address: u32) -> Option<(Vec<u8>, u32)> {
    let (hunk, offset) = locate(address)?;
    let program = crate::env::current_exe().ok()?;
    let mut symbols = program.clone().into_os_string();
    symbols.push(".sym");
    [symbols.into(), program]
        .iter()
        .find_map(|path: &crate::path::PathBuf| search(path, hunk, offset))
        .map(|(name, start)| (name, address - offset + start))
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
    // The 68k stack is word aligned: a return address can sit at any even
    // address, so every word boundary is a candidate slot.
    let start = ((&marker as *const u32).addr() + 1) & !1;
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
    for slot in (start..end).step_by(2) {
        // SAFETY: the even slot is inside the current task's live stack.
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

/// Offsets of exec's lists of resources, devices and libraries in ExecBase.
const EXEC_LISTS: [usize; 3] = [336, 350, 378];

/// Whether `node` is on the exec list whose header is at `list`.
///
/// # Safety
/// `list` must be an exec list header, which must not change meanwhile.
unsafe fn listed(list: usize, node: usize) -> bool {
    // SAFETY: the caller's list is valid and stays so; each node links to
    // the next, and the tail's successor is NULL.
    unsafe {
        let mut current = with_exposed_provenance::<u32>(list).read() as usize;
        for _ in 0..4096 {
            let next = with_exposed_provenance::<u32>(current).read() as usize;
            if next == 0 {
                return false;
            }
            if current == node {
                return true;
            }
            current = next;
        }
    }
    false
}

/// The text at `address` if it is a short, printable, NUL-terminated name
/// in memory exec knows of or in ROM.
fn readable_name(address: u32) -> Option<&'static [u8]> {
    let in_rom = (0x00E0_0000..0x00E8_0000).contains(&address) || (0x00F0_0000..0x0100_0000).contains(&address);
    // SAFETY: TypeOfMem accepts any address.
    if address == 0 || !(in_rom || unsafe { sys::type_of_mem(address) } != 0) {
        return None;
    }
    // SAFETY: the bytes are in RAM or ROM; at most 64 are read.
    let byte = |index: usize| unsafe { with_exposed_provenance::<u8>(address as usize + index).read() };
    let length = (0..64).find(|&index| byte(index) == 0)?;
    // SAFETY: the `length` bytes before the NUL were just read.
    let name = unsafe { crate::slice::from_raw_parts(with_exposed_provenance::<u8>(address as usize), length) };
    (length > 0 && name.iter().all(|&byte| (0x20..0x7F).contains(&byte))).then_some(name)
}

/// Names the library, device or resource whose base a register holds. One
/// on exec's lists is named with its version; one no longer listed is named
/// from what is left of it, as a crash in the Close vector of a library
/// closed once too often, and so expunged, leaves it.
fn write_base(out: &mut impl Write, register: &str, base: u32) -> io::Result<()> {
    // SAFETY: TypeOfMem accepts any address.
    if base & 1 != 0 || unsafe { sys::type_of_mem(base) } == 0 {
        return Ok(());
    }
    // SAFETY: the base is in RAM exec knows of; a node's type is at 8 and
    // its name at 10.
    let (kind, name) = unsafe {
        (
            with_exposed_provenance::<u8>(base as usize + 8).read(),
            with_exposed_provenance::<u32>(base as usize + 10).read(),
        )
    };
    // NT_DEVICE, NT_RESOURCE, NT_LIBRARY.
    let Some(name) = readable_name(name).filter(|_| matches!(kind, 3 | 8 | 9)) else { return Ok(()) };
    let exec = with_exposed_provenance::<u32>(4);
    // SAFETY: ExecBase is at 4; under Forbid exec's lists do not change.
    let on_list = unsafe {
        let exec = exec.read() as usize;
        sys::forbid();
        let found = EXEC_LISTS.iter().any(|&offset| listed(exec + offset, base as usize));
        sys::permit();
        found
    };
    write!(out, "{register} ")?;
    if on_list {
        out.write_all(b"is ")?;
        out.write_all(name)?;
        if kind != 8 {
            // SAFETY: a listed library or device has its version at 20 and revision at 22.
            let (version, revision) = unsafe {
                (
                    with_exposed_provenance::<u16>(base as usize + 20).read(),
                    with_exposed_provenance::<u16>(base as usize + 22).read(),
                )
            };
            write!(out, " {version}.{revision}")?;
        }
        writeln!(out)
    } else {
        out.write_all(b"was ")?;
        out.write_all(name)?;
        writeln!(out, ", no longer listed: closed once too often and expunged?")
    }
}

fn write_report(out: &mut impl Write, info: &CrashInfo) -> io::Result<()> {
    let probe = __amiga_stack_probe as unsafe extern "C" fn() as usize as u32
        ..__amiga_stack_probe_end as unsafe extern "C" fn() as usize as u32;
    if info.trap == TRAPV && probe.contains(&info.pc) {
        let free = (info.registers[15] + PROBE_FRAME).saturating_sub(stack_base() as u32);
        writeln!(
            out,
            "\n*** Stack overflow: a function needs {} bytes of stack and {free} are free",
            info.registers[0],
        )?;
    } else {
        writeln!(out, "\n*** Program crashed: {} (exception {})", describe(info.trap), info.trap)?;
    }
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
    // A library's code runs with its base in A6, and exec's OpenLibrary and
    // CloseLibrary take one in A1.
    let (a1, a6) = (info.registers[9], info.registers[14]);
    write_base(out, "A6", a6)?;
    if a1 != a6 {
        write_base(out, "A1", a1)?;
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
        write!(out, " {index}=${:08X}", hunk.file_size)?;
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
