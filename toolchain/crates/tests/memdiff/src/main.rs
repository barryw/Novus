//! Where free memory goes.
//!
//! `Run >NIL: memdiff watch FILE` records exec's free memory chunks, then
//! waits. `memdiff take` makes it record them again and write to FILE what
//! was free the first time and is allocated now: the total, then each range
//! with what owns it where that can be told (a task's structure, stack or
//! memory list, a command's code, a library, device, port or other exec
//! node, a screen, window, layer or clip rectangle), or else its first bytes.
//! `memdiff stop` ends the watcher. `memdiff who ADDRESS LENGTH` shows the
//! first 256 bytes of a range and every long word in memory that points into
//! it, with its owner: what holds a range `take` cannot name.
//! `memdiff run COMMAND` records just before and just after one command and
//! prints what it left allocated, with what points into the ranges it cannot
//! name: no watcher, and nothing typed between the records.
//! `memdiff fail [+N] PROGRAM ARGS` runs PROGRAM on this process once to
//! count its allocations, then again and again, failing its Nth allocation,
//! then its N+1th, and so on, and prints what each run left allocated: every
//! failure path, checked for leaks. `memdiff starve [+N] PROGRAM ARGS` fails
//! every allocation from the Nth on. N is 1 unless given. `memdiff leak`
//! leaks when its second allocation fails: `memdiff fail memdiff leak` must
//! report it. `memdiff time [-n N] PROGRAM ARGS` runs PROGRAM on this
//! process N times (1 unless given) and prints each run's wall time and the
//! time this process had the CPU, from the E-Clock, then the minimum, median
//! and maximum. Loading the program is not timed. CPU time is this process's
//! own: processes the program starts count only in the wall time.
//! `memdiff sleep TICKS` waits that many 50ths of a second without using the
//! CPU: `memdiff time memdiff sleep 50` must show about 1 s of wall time and
//! almost no CPU time.
//! `memdiff hang TICKS FILE` writes FILE.0 or FILE.1 every TICKS ticks with where
//! each task waits: started with `Run` before a program that may hang.
//!
//! Everything the watcher uses is allocated before the first record, so its
//! own memory never moves. Run `Avail FLUSH` before each record, so that
//! fonts, libraries and devices no one has open are gone. FILE's own blocks
//! show as allocated when it is on the RAM disk, starting `memdiff:`.

// The fault patches are 68k assembly, which Rust has not stabilized.
#![feature(asm_experimental_arch)]

use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition};
use std::ffi::CStr;
use std::fmt::Write as _;

const PORT: &CStr = c"memdiff";
const LABEL: usize = 48;
/// Ranges listed in a report, the largest first.
const LISTED: usize = 24;

/// A range of memory and what it is.
#[derive(Clone, Copy)]
struct Owner {
    start: u32,
    end: u32,
    label: [u8; LABEL],
}

/// One record. Its room is reserved before task switching is forbidden, so
/// nothing allocates while it is filled.
struct Record {
    free: Vec<(u32, u32)>,
    owners: Vec<Owner>,
    notes: String,
}

impl Record {
    fn new() -> Self {
        Record { free: Vec::with_capacity(8192), owners: Vec::with_capacity(16384), notes: String::with_capacity(1024) }
    }
}

/// `prefix` and the NUL-terminated `name`, cut to fit.
///
/// # Safety
/// `name` is null or a NUL-terminated string.
unsafe fn label(prefix: &str, name: *const u8) -> [u8; LABEL] {
    let bytes = if name.is_null() { &[][..] } else { unsafe { CStr::from_ptr(name.cast()) }.to_bytes() };
    join(prefix, bytes)
}

fn join(prefix: &str, name: &[u8]) -> [u8; LABEL] {
    let mut out = [0u8; LABEL];
    let n = prefix.len().min(LABEL - 1);
    out[..n].copy_from_slice(&prefix.as_bytes()[..n]);
    let more = name.len().min(LABEL - 1 - n);
    out[n..n + more].copy_from_slice(&name[..more]);
    out
}

fn text(label: &[u8]) -> std::borrow::Cow<'_, str> {
    let end = label.iter().position(|&b| b == 0).unwrap_or(label.len());
    String::from_utf8_lossy(&label[..end])
}

fn push(record: &mut Record, start: u32, length: u32, label: [u8; LABEL]) {
    if record.owners.len() < record.owners.capacity() && length > 0 {
        record.owners.push(Owner { start, end: start.saturating_add(length), label });
    }
}

/// Every node of `list` as the range `size` gives: bytes before and after
/// the node.
///
/// # Safety
/// Task switching is forbidden and `list` is an exec list.
unsafe fn nodes(record: &mut Record, list: *const t::List, kind: &str, size: impl Fn(*const t::Node) -> (u32, u32)) {
    unsafe {
        let mut node = (*list).lh_Head as *const t::Node;
        while !(*node).ln_Succ.is_null() {
            let (before, after) = size(node);
            push(record, (node as u32).wrapping_sub(before), before + after, label(kind, (*node).ln_Name.cast()));
            node = (*node).ln_Succ;
        }
    }
}

/// A task's structure, stack and memory list, and the code of the command
/// a shell process runs.
///
/// # Safety
/// Task switching is forbidden and `task` is a task.
unsafe fn task(record: &mut Record, task: *const t::Task) {
    unsafe {
        let name = (*task).tc_Node.ln_Name as *const u8;
        let process = (*task).tc_Node.ln_Type == t::NT_PROCESS as u8;
        let size = if process { size_of::<t::Process>() } else { size_of::<t::Task>() };
        push(record, task as u32, size as u32, label("task ", name));
        let lower = (*task).tc_SPLower as u32;
        push(record, lower, ((*task).tc_SPUpper as u32).wrapping_sub(lower), label("stack of ", name));
        let mut list = (*task).tc_MemEntry.lh_Head as *const t::MemList;
        while !(*list).ml_Node.ln_Succ.is_null() {
            let count = (*list).ml_NumEntries as usize;
            let entries = (&raw const (*list).ml_ME) as *const t::MemEntry;
            let length = size_of::<t::MemList>() + count.saturating_sub(1) * size_of::<t::MemEntry>();
            push(record, list as u32, length as u32, label("memory list of ", name));
            for index in 0..count {
                let entry = entries.add(index);
                push(record, (*entry).me_Un.meu_Addr as u32, (*entry).me_Length, label("memory of ", name));
            }
            list = (*list).ml_Node.ln_Succ as *const t::MemList;
        }
        if !process {
            return;
        }
        let cli = (((*(task as *const t::Process)).pr_CLI.0 as u32) << 2) as *const t::CommandLineInterface;
        if cli.is_null() {
            return;
        }
        // The command's name is a BCPL string: a length, then the bytes.
        let command = (((*cli).cli_CommandName.0 as u32) << 2) as *const u8;
        let command = if command.is_null() { &[][..] } else { std::slice::from_raw_parts(command.add(1), *command as usize) };
        let mut segment = ((*cli).cli_Module.0 as u32) << 2;
        let mut count = 0;
        while segment != 0 && count < 1000 {
            // A segment is its length in bytes, the next segment, then code.
            let length = *((segment - 4) as *const u32);
            push(record, segment - 4, length, join("code of ", command));
            segment = *(segment as *const u32) << 2;
            count += 1;
        }
    }
}

/// A chain of clip rectangles; how many there are.
///
/// # Safety
/// Task switching is forbidden and `rect` starts a chain of clip rectangles.
unsafe fn cliprects(record: &mut Record, mut rect: *const t::ClipRect, kind: &str, title: *const u8) -> u32 {
    let mut count = 0;
    while !rect.is_null() && count < 100_000 {
        push(record, rect as u32, size_of::<t::ClipRect>() as u32, unsafe { label(kind, title) });
        rect = unsafe { (*rect).Next };
        count += 1;
    }
    count
}

struct Bases {
    exec: Exec,
    graphics: Graphics,
    intuition: Intuition,
}

/// Fills `record` with exec's free chunks, sorted, and the owners it can
/// name; its notes with the screens' spare clip rectangles.
fn snapshot(bases: &Bases, record: &mut Record) {
    record.free.clear();
    record.owners.clear();
    record.notes.clear();
    let base = bases.exec.as_raw() as *const t::ExecBase;
    let gfx = bases.graphics.as_raw() as *const t::GfxBase;
    let ib = bases.intuition.as_raw() as *const t::IntuitionBase;
    let mut spare = [(0u32, [0u8; LABEL]); 16];
    let mut screens = 0;
    let forbidden = bases.exec.Forbid();
    // SAFETY: task switching is forbidden, so the lists walked here do not
    // change; only reads are made, into room reserved before.
    unsafe {
        let mut header = (*base).MemList.lh_Head as *const t::MemHeader;
        while !(*header).mh_Node.ln_Succ.is_null() {
            let mut chunk = (*header).mh_First as *const t::MemChunk;
            while !chunk.is_null() && record.free.len() < record.free.capacity() {
                record.free.push((chunk as u32, (*chunk).mc_Bytes));
                chunk = (*chunk).mc_Next;
            }
            header = (*header).mh_Node.ln_Succ as *const t::MemHeader;
        }
        let library = |node: *const t::Node| {
            let library = node as *const t::Library;
            ((*library).lib_NegSize as u32, (*library).lib_PosSize as u32)
        };
        nodes(record, &raw const (*base).LibList, "library ", library);
        nodes(record, &raw const (*base).DeviceList, "device ", library);
        nodes(record, &raw const (*base).ResourceList, "resource ", |_| (0, size_of::<t::Library>() as u32));
        nodes(record, &raw const (*base).PortList, "port ", |_| (0, size_of::<t::MsgPort>() as u32));
        nodes(record, &raw const (*base).SemaphoreList, "semaphore ", |_| (0, size_of::<t::SignalSemaphore>() as u32));
        nodes(record, &raw const (*gfx).TextFonts, "font ", |_| (0, size_of::<t::TextFont>() as u32));
        for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
            let mut node = (*list).lh_Head as *const t::Node;
            while !(*node).ln_Succ.is_null() {
                task(record, node as *const t::Task);
                node = (*node).ln_Succ;
            }
        }
        task(record, (*base).ThisTask);
        let mut screen = (*ib).FirstScreen as *const t::Screen;
        while !screen.is_null() {
            let title = (*screen).DefaultTitle as *const u8;
            push(record, screen as u32, size_of::<t::Screen>() as u32, label("screen ", title));
            let mut window = (*screen).FirstWindow as *const t::Window;
            while !window.is_null() {
                push(record, window as u32, size_of::<t::Window>() as u32, label("window ", (*window).Title as *const u8));
                window = (*window).NextWindow;
            }
            let mut layer = (*screen).LayerInfo.top_layer as *const t::Layer;
            while !layer.is_null() {
                push(record, layer as u32, size_of::<t::Layer>() as u32, label("layer on ", title));
                cliprects(record, (*layer).ClipRect, "clip rectangle on ", title);
                layer = (*layer).back;
            }
            let count = cliprects(record, (*screen).LayerInfo.FreeClipRects, "spare clip rectangle of ", title);
            if screens < spare.len() {
                spare[screens] = (count, label("", title));
                screens += 1;
            }
            screen = (*screen).NextScreen;
        }
    }
    bases.exec.Permit(forbidden);
    if record.free.len() == record.free.capacity() {
        let _ = writeln!(record.notes, "memdiff: more than {} free chunks", record.free.capacity());
    }
    if record.owners.len() == record.owners.capacity() {
        let _ = writeln!(record.notes, "memdiff: more than {} owners", record.owners.capacity());
    }
    record.free.sort_unstable();
    for (count, title) in &spare[..screens] {
        let _ = writeln!(record.notes, "screen {}: {count} spare clip rectangles", text(title));
    }
}

/// The parts of the sorted, disjoint ranges `from` that none of `minus`
/// covers, into `out` up to its capacity.
fn subtract(from: &[(u32, u32)], minus: &[(u32, u32)], out: &mut Vec<(u32, u32)>) {
    out.clear();
    let mut j = 0;
    for &(start, length) in from {
        let (mut x, end) = (start as u64, start as u64 + length as u64);
        while j < minus.len() && minus[j].0 as u64 + minus[j].1 as u64 <= x {
            j += 1;
        }
        let mut k = j;
        while x < end && out.len() < out.capacity() {
            if k < minus.len() && (minus[k].0 as u64) < end {
                let (c, d) = (minus[k].0 as u64, minus[k].0 as u64 + minus[k].1 as u64);
                if c > x {
                    out.push((x as u32, (c - x) as u32));
                }
                x = x.max(d);
                k += 1;
            } else {
                out.push((x as u32, (end - x) as u32));
                x = end;
            }
        }
    }
}

fn total(ranges: &[(u32, u32)]) -> u64 {
    ranges.iter().map(|&(_, length)| length as u64).sum()
}

/// Writes the two smallest owners of `start..end`, if the smallest is not
/// larger than 256 KiB: a task's memory list can hold a range as large as a
/// board's memory, which says nothing. Whether it wrote any.
fn owned(out: &mut String, owners: &[Owner], start: u32, end: u64) -> bool {
    let mut best: [Option<&Owner>; 2] = [None, None];
    for owner in owners.iter().filter(|o| (o.start as u64) < end && o.end > start) {
        let size = |o: &Owner| o.end - o.start;
        if best[0].is_none_or(|b| size(owner) < size(b)) {
            best = [Some(owner), best[0]];
        } else if best[1].is_none_or(|b| size(owner) < size(b)) {
            best[1] = Some(owner);
        }
    }
    let Some(first) = best[0].filter(|o| o.end - o.start <= 256 * 1024) else {
        return false;
    };
    let _ = write!(out, "{}", text(&first.label));
    if let Some(second) = best[1] {
        let _ = write!(out, "; {}", text(&second.label));
    }
    true
}

/// `count` bytes at `at` in hexadecimal, a space every four.
fn hex(out: &mut String, at: u32, count: u32) {
    for i in 0..count {
        // SAFETY: plain memory with no MMU: reading it has no effect, and it
        // is read only to be shown.
        let byte = unsafe { std::ptr::read_volatile((at + i) as *const u8) };
        let _ = write!(out, "{byte:02x}{}", if i % 4 == 3 { " " } else { "" });
    }
}

/// Prints the first 256 bytes of `start..start + length`, then each long
/// word in memory that points into it, with its owner and the 20 bytes
/// from 8 before it: what keeps an allocation that `take` cannot name.
fn who(start: u32, length: u32) {
    let bases = Bases {
        exec: Exec::open(37).expect("exec"),
        graphics: Graphics::open(37).expect("graphics"),
        intuition: Intuition::open(37).expect("intuition"),
    };
    let mut record = Record::new();
    snapshot(&bases, &mut record);
    let mut out = String::new();
    scan(&bases, &record, start, length, (256, 16), &[], &mut out);
    print!("{out}");
}

/// The address range a table's room covers.
fn room<T>(table: &Vec<T>) -> (u32, u32) {
    let start = table.as_ptr() as u32;
    (start, start + (table.capacity() * size_of::<T>()) as u32)
}

/// Writes the first `shown` bytes of `start..start + length`, then each
/// long word in memory that points into it, with its owner from `record`:
/// up to `most`, none in free memory, `skip`, `record`'s tables or this
/// task's stack.
fn scan(bases: &Bases, record: &Record, start: u32, length: u32, (shown, most): (u32, u32), skip: &[(u32, u32)], out: &mut String) {
    let end = start as u64 + length as u64;
    for row in 0..length.min(shown).div_ceil(16) {
        let at = start + row * 16;
        let count = (length - row * 16).min(16);
        let _ = write!(out, "{at:08x} ");
        hex(out, at, count);
        for i in 0..count {
            // SAFETY: as in `hex`.
            let byte = unsafe { std::ptr::read_volatile((at + i) as *const u8) };
            out.push(if (0x20..0x7f).contains(&byte) { byte as char } else { '.' });
        }
        out.push('\n');
    }
    // This program's own tables and stack hold the addresses too.
    let base = bases.exec.as_raw() as *const t::ExecBase;
    let mut own = [room(&record.owners), room(&record.free), (0, 0)];
    let mut headers = [(0u32, 0u32); 16];
    let mut count = 0;
    let forbidden = bases.exec.Forbid();
    // SAFETY: task switching is forbidden while exec's lists are read.
    unsafe {
        let me = (*base).ThisTask;
        own[2] = ((*me).tc_SPLower as u32, (*me).tc_SPUpper as u32);
        let mut header = (*base).MemList.lh_Head as *const t::MemHeader;
        while !(*header).mh_Node.ln_Succ.is_null() && count < headers.len() {
            headers[count] = ((*header).mh_Lower as u32, (*header).mh_Upper as u32);
            count += 1;
            header = (*header).mh_Node.ln_Succ as *const t::MemHeader;
        }
    }
    bases.exec.Permit(forbidden);
    // What is free holds only what was there before it was freed.
    let free = |at: u32| {
        let i = record.free.partition_point(|&(start, _)| start <= at);
        i > 0 && (at as u64) < record.free[i - 1].0 as u64 + record.free[i - 1].1 as u64
    };
    let mut found = 0;
    'scan: for &(lower, upper) in &headers[..count] {
        let mut at = (lower + 1) & !1;
        while at + 4 <= upper {
            // SAFETY: inside a memory header's range, read only.
            let value = unsafe { std::ptr::read_volatile(at as *const u32) };
            if (start as u64..end).contains(&(value as u64))
                && !own.iter().chain(skip).any(|&(a, b)| (a..b).contains(&at))
                && !free(at)
            {
                let _ = write!(out, "{at:08x} = {value:08x} in ");
                if !owned(out, &record.owners, at, at as u64 + 4) {
                    out.push('?');
                }
                out.push_str("\n    ");
                // Not past the header's end: past a board's last byte
                // may be no memory at all.
                let from = at.saturating_sub(8).max(lower);
                hex(out, from, (upper - from).min(20));
                out.push('\n');
                found += 1;
                if found == most {
                    break 'scan;
                }
            }
            at += 2;
        }
    }
    let _ = writeln!(out, "memdiff: {found} pointers into the range");
}

/// Runs `command` in a new shell on this one's console with a record just
/// before and just after it, each after `Avail FLUSH`, then prints what the
/// command left allocated and what points into the largest ranges that
/// cannot be named. Nothing typed between the records can move memory.
fn run(command: &str) {
    let bases = Bases {
        exec: Exec::open(37).expect("exec"),
        graphics: Graphics::open(37).expect("graphics"),
        intuition: Intuition::open(37).expect("intuition"),
    };
    let dos = Dos::open(37).expect("dos");
    let command = std::ffi::CString::new(command).expect("command");
    let (mut then, mut now) = (Record::new(), Record::new());
    let (mut taken, mut given) = (Vec::with_capacity(8192), Vec::with_capacity(8192));
    let mut out = String::with_capacity(64 * 1024);
    let mut scratch = String::with_capacity(256);
    let shell = |line: &CStr| {
        let tags = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the line is NUL-terminated and the tag list ends; the
        // shell uses this process's Input and Output, which stay open.
        unsafe { amiga_sys::dos::SystemTagList(dos.as_raw() as _, line.as_ptr().cast(), tags.as_ptr()) }
    };
    shell(c"Avail >NIL: FLUSH");
    // Lets the shell that ran it end first.
    dos.Delay(50);
    snapshot(&bases, &mut then);
    let code = shell(&command);
    shell(c"Avail >NIL: FLUSH");
    dos.Delay(150);
    snapshot(&bases, &mut now);
    report(&then, &now, &mut taken, &mut given, &mut out);
    let _ = writeln!(out, "memdiff: the command returned {code}");
    let text = out.as_ptr() as u32;
    let skip = [room(&then.free), room(&then.owners), room(&taken), room(&given), (text, text + out.capacity() as u32)];
    // Only when memory is missing; `report` sorted the ranges, the
    // largest first. Few lines, so that all of it fits one window.
    let missing = total(&taken) > total(&given);
    for &(start, length) in taken.iter().filter(|_| missing).filter(|&&(_, length)| length >= 64).take(2) {
        scratch.clear();
        if !owned(&mut scratch, &now.owners, start, start as u64 + length as u64) {
            let _ = writeln!(out, "memdiff: {start:08x} {length}:");
            scan(&bases, &now, start, length, (32, 6), &skip, &mut out);
        }
    }
    print!("{out}");
}

/// What the patched functions read: whose calls to count and which one to
/// fail. Written by `fault` only while nothing is counted, and otherwise only
/// by the patches, which run one at a time on 68k.
#[repr(C)]
struct Fault {
    /// The task the program runs on.
    target: u32,
    /// Counted calls left until the one that fails; 0 counts none.
    countdown: u32,
    /// Calls made to fail.
    failed: u32,
    /// Nonzero: every counted call after the first failure fails too.
    sticky: u32,
    /// Calls counted.
    counted: u32,
    /// How many of `tasks` are in use.
    known: u32,
    /// The first failed call: which of `PATCHED`, its D0 (the size, for the
    /// allocations), and the address it would have returned to.
    kind: u32,
    size: u32,
    caller: u32,
    /// The long words above the first failed call's return address on its
    /// stack, where the program's own return addresses are when the caller
    /// is the ROM.
    stack: [u32; 48],
    /// The patched functions as they were.
    old: [u32; 6],
    /// The program's code, where `log` looks for its return addresses.
    text_start: u32,
    text_end: u32,
    /// Entries of `log` in use.
    logged: u32,
    /// Each counted call that was not failed: what it returned, its D0 (the
    /// size), the address it returned to, and the first address in the
    /// program's code above that on the stack, or 0.
    log: [[u32; 4]; LOGGED],
    /// The tasks there before the program ran, other than `target`: what
    /// they call is not counted. A task the program starts is counted.
    tasks: [u32; 128],
}

static mut FAULT: Fault = Fault {
    target: 0, countdown: 0, failed: 0, sticky: 0, counted: 0, known: 0,
    kind: 0, size: 0, caller: 0, stack: [0; 48], old: [0; 6],
    text_start: 0, text_end: 0, logged: 0, log: [[0; 4]; LOGGED], tasks: [0; 128],
};

/// Calls `log` has room for.
const LOGGED: usize = 2048;

/// The patched exec functions, by library vector offset, in the order of
/// `old`: each way a program can be refused what it asks for.
const PATCHED: [(i32, &str); 6] =
    [(-198, "AllocMem"), (-684, "AllocVec"), (-708, "AllocPooled"), (-552, "OpenLibrary"), (-444, "OpenDevice"), (-330, "AllocSignal")];

macro_rules! patch {
    ($name:ident, $index:literal, $($failure:literal),+) => {
        /// Counts a call made by the program, fails the chosen one the way
        /// the function fails, and otherwise goes on to the function it
        /// replaced with every register as it came.
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                // Room for the address to go on to, then the registers used.
                "subq.l #4,%sp",
                "movem.l %d0-%d1/%a0-%a1,-(%sp)",
                "lea {fault},%a1",
                "move.l ({countdown},%a1),%d0",
                "beq 6f",
                "move.l ({this_task},%a6),%d1",
                "cmp.l ({target},%a1),%d1",
                "beq 4f",
                // Not the program's task: count it only if it is not one of
                // the tasks that were there before.
                "move.l ({known},%a1),%d0",
                "lea ({tasks},%a1),%a0",
                "2:",
                "tst.l %d0",
                "beq 4f",
                "subq.l #1,%d0",
                "cmp.l (%a0),%d1",
                "lea (4,%a0),%a0",
                "bne 2b",
                "bra 6f",
                "4:",
                "move.l ({counted},%a1),%d0",
                "addq.l #1,%d0",
                "move.l %d0,({counted},%a1)",
                "move.l ({countdown},%a1),%d0",
                "subq.l #1,%d0",
                "move.l %d0,({countdown},%a1)",
                "bne 12f",
                "move.l ({failed},%a1),%d0",
                "addq.l #1,%d0",
                "move.l %d0,({failed},%a1)",
                // The first failure is the one reported.
                "subq.l #1,%d0",
                "bne 3f",
                "moveq #{index},%d0",
                "move.l %d0,({kind},%a1)",
                "move.l (%sp),%d0",
                "move.l %d0,({size},%a1)",
                "move.l (20,%sp),%d0",
                "move.l %d0,({caller},%a1)",
                "lea (24,%sp),%a0",
                "move.l %a1,-(%sp)",
                "lea ({stack},%a1),%a1",
                "moveq #48,%d1",
                "7:",
                "move.l (%a0),%d0",
                "move.l %d0,(%a1)",
                "lea (4,%a0),%a0",
                "lea (4,%a1),%a1",
                "subq.l #1,%d1",
                "bne 7b",
                "move.l (%sp)+,%a1",
                "3:",
                "move.l ({sticky},%a1),%d0",
                "beq 5f",
                // Sticky: the next counted call fails too.
                "moveq #1,%d0",
                "move.l %d0,({countdown},%a1)",
                "5:",
                "movem.l (%sp)+,%d0-%d1/%a0-%a1",
                "addq.l #4,%sp",
                $($failure,)+
                // Counted, not failed: call the function, then log the call.
                "12:",
                "movem.l (%sp)+,%d0-%d1/%a0-%a1",
                "move.l %a2,(%sp)",
                "move.l %d0,-(%sp)",
                "lea {fault},%a2",
                "move.l ({old},%a2),%a2",
                "jsr (%a2)",
                // Stack: saved D0-D1/A0-A1, the size, A2, the return address.
                "movem.l %d0-%d1/%a0-%a1,-(%sp)",
                "lea {fault},%a1",
                "move.l ({logged},%a1),%d1",
                "cmpi.l #{entries},%d1",
                "bcc 9f",
                "addq.l #1,%d1",
                "move.l %d1,({logged},%a1)",
                "subq.l #1,%d1",
                "lsl.l #4,%d1",
                "lea ({log},%a1),%a0",
                "adda.l %d1,%a0",
                "move.l %d0,(%a0)",
                "move.l (16,%sp),(4,%a0)",
                "move.l (24,%sp),(8,%a0)",
                "moveq #0,%d0",
                "move.l %d0,(12,%a0)",
                "move.l %a0,-(%sp)",
                "lea (32,%sp),%a0",
                "moveq #64,%d1",
                "8:",
                "move.l (%a0),%d0",
                "cmp.l ({text_start},%a1),%d0",
                "bcs 10f",
                "cmp.l ({text_end},%a1),%d0",
                "bcc 10f",
                "move.l (%sp),%a0",
                "move.l %d0,(12,%a0)",
                "bra 11f",
                "10:",
                "lea (4,%a0),%a0",
                "subq.l #1,%d1",
                "bne 8b",
                "11:",
                "addq.l #4,%sp",
                "9:",
                "movem.l (%sp)+,%d0-%d1/%a0-%a1",
                "addq.l #4,%sp",
                "move.l (%sp)+,%a2",
                "rts",
                "6:",
                "lea {fault},%a1",
                "move.l ({old},%a1),%d0",
                "move.l %d0,(16,%sp)",
                "movem.l (%sp)+,%d0-%d1/%a0-%a1",
                "rts",
                fault = sym FAULT,
                index = const $index,
                this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
                target = const core::mem::offset_of!(Fault, target),
                countdown = const core::mem::offset_of!(Fault, countdown),
                failed = const core::mem::offset_of!(Fault, failed),
                sticky = const core::mem::offset_of!(Fault, sticky),
                counted = const core::mem::offset_of!(Fault, counted),
                known = const core::mem::offset_of!(Fault, known),
                kind = const core::mem::offset_of!(Fault, kind),
                size = const core::mem::offset_of!(Fault, size),
                caller = const core::mem::offset_of!(Fault, caller),
                stack = const core::mem::offset_of!(Fault, stack),
                tasks = const core::mem::offset_of!(Fault, tasks),
                text_start = const core::mem::offset_of!(Fault, text_start),
                text_end = const core::mem::offset_of!(Fault, text_end),
                logged = const core::mem::offset_of!(Fault, logged),
                log = const core::mem::offset_of!(Fault, log),
                entries = const LOGGED,
                old = const core::mem::offset_of!(Fault, old) + 4 * $index,
            )
        }
    };
}
// Allocations and OpenLibrary fail with NULL; AllocSignal with -1;
// OpenDevice with a nonzero result that is also the request's io_Error.
patch!(alloc_mem, 0, "moveq #0,%d0", "rts");
patch!(alloc_vec, 1, "moveq #0,%d0", "rts");
patch!(alloc_pooled, 2, "moveq #0,%d0", "rts");
patch!(open_library, 3, "moveq #0,%d0", "rts");
patch!(open_device, 4, "moveq #-1,%d0", "move.b %d0,(31,%a1)", "rts");
patch!(alloc_signal, 5, "moveq #-1,%d0", "rts");

/// Where `address` is in the loaded program: its hunk and offset there.
fn place(segments: t::BPTR, address: u32) -> Option<(usize, u32)> {
    let mut segment = (segments.0 as u32) << 2;
    let mut hunk = 0;
    while segment != 0 {
        // SAFETY: a loaded segment list: each segment is its length (the
        // long word before it), the next segment's BPTR, then the hunk.
        let (length, next) = unsafe { (*((segment - 4) as *const u32), *(segment as *const u32)) };
        let start = segment + 4;
        if (start..segment - 4 + length).contains(&address) {
            return Some((hunk, address - start));
        }
        segment = next << 2;
        hunk += 1;
    }
    None
}

/// Runs `program` with `words` on this process again and again: the first
/// run counts its allocations, then run `from` fails its `from`th
/// allocation, the next run the one after, until a run makes no more. With
/// `sticky`, every allocation after the failed one fails as well. Each run
/// loads the program afresh, since its statics are not set up again. Prints
/// a line per run, and what a run left allocated, if anything.
fn fault(sticky: bool, from: u32, program: &str, words: &[&str]) {
    let bases = Bases {
        exec: Exec::open(37).expect("exec"),
        graphics: Graphics::open(37).expect("graphics"),
        intuition: Intuition::open(37).expect("intuition"),
    };
    let dos = Dos::open(37).expect("dos");
    // Only through this pointer: a reference to a static the patches write
    // would be unsound.
    let fault = &raw mut FAULT;
    let program = std::ffi::CString::new(program).expect("program");
    let line = format!("{}\n", shell_line(words));
    let (mut then, mut now) = (Record::new(), Record::new());
    let (mut taken, mut given) = (Vec::with_capacity(8192), Vec::with_capacity(8192));
    let mut out = String::with_capacity(64 * 1024);
    // Reused each round: the harness must not grow its heap between the
    // snapshots, or the growth reads as a leak of the program's.
    let mut place_line = String::with_capacity(1024);
    // What `Avail FLUSH` does, without needing the command: a request no
    // memory can meet makes exec call its low-memory handlers, which expunge
    // libraries, devices and fonts no one has open. Then a moment for tasks
    // the program started to finish ending.
    let flush = || {
        for _ in 0..4 {
            // SAFETY: freed at once with the size it was asked for, in the
            // unlikely case it is given.
            unsafe {
                let block = amiga_sys::exec::AllocMem(amiga_sys::exec_base(), 0x7fff_fff0, t::MEMF_PUBLIC);
                if !block.is_null() {
                    amiga_sys::exec::FreeMem(amiga_sys::exec_base(), block, 0x7fff_fff0);
                }
            }
        }
        dos.Delay(25);
    };
    let base = bases.exec.as_raw() as *mut t::ExecBase;
    let patches = [alloc_mem as *const core::ffi::c_void, alloc_vec as _, alloc_pooled as _, open_library as _, open_device as _, alloc_signal as _];
    let forbidden = bases.exec.Forbid();
    // SAFETY: under Forbid no other task runs between a patch going in and
    // its original being stored, and countdown is 0, so the patches only
    // pass calls on until a run is armed.
    unsafe {
        for (index, (&(offset, _), &patch)) in PATCHED.iter().zip(&patches).enumerate() {
            (*fault).old[index] = amiga_sys::exec::SetFunction(bases.exec.as_raw(), base.cast(), offset, patch) as u32;
        }
    }
    bases.exec.Permit(forbidden);
    let mut round = 0;
    let mut total_counted = 0;
    loop {
        // SAFETY: the file is a program, run once from this load.
        let segments = match unsafe { dos.LoadSeg(&program) } {
            Ok(segments) => segments,
            Err(_) => {
                println!("memdiff: cannot load {}", program.to_string_lossy());
                break;
            }
        };
        flush();
        snapshot(&bases, &mut then);
        let failing = if round == 0 { u32::MAX } else { from + round - 1 };
        let forbidden = bases.exec.Forbid();
        // SAFETY: nothing is counted while the fields are set: countdown is
        // written last. The task lists do not change under Forbid.
        unsafe {
            (*fault).target = (*base).ThisTask as u32;
            (*fault).known = 0;
            for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
                let mut node = (*list).lh_Head;
                while !(*node).ln_Succ.is_null() {
                    if ((*fault).known as usize) < (*fault).tasks.len() {
                        (*fault).tasks[(*fault).known as usize] = node as u32;
                        (*fault).known += 1;
                    }
                    node = (*node).ln_Succ;
                }
            }
            (*fault).failed = 0;
            (*fault).counted = 0;
            (*fault).logged = 0;
            let code = (segments.as_raw().0 as u32) << 2;
            (*fault).text_start = code + 4;
            (*fault).text_end = code - 4 + *((code - 4) as *const u32);
            (*fault).sticky = sticky as u32;
            core::ptr::write_volatile(&raw mut (*fault).countdown, failing);
        }
        bases.exec.Permit(forbidden);
        // SAFETY: the segments are a program that returns to RunCommand; the
        // line ends with a newline, as RunCommand wants.
        let code = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as i32) };
        // SAFETY: a single long word write; the patches read it each call.
        let (counted, failed) = unsafe {
            core::ptr::write_volatile(&raw mut (*fault).countdown, 0);
            ((*fault).counted, (*fault).failed)
        };
        // Where the failed call was made: the caller, or when that is not in
        // the program (a library calling on its behalf), the return
        // addresses on its stack that are.
        place_line.clear();
        if failed > 0 && round > 0 {
            // SAFETY: nothing writes the fields while nothing is counted.
            let (kind, size, caller, stack) = unsafe { ((*fault).kind, (*fault).size, (*fault).caller, (*fault).stack) };
            let _ = write!(place_line, "memdiff: failed {}({size}) from ", PATCHED[kind as usize % PATCHED.len()].1);
            let mut shown = 0;
            for address in core::iter::once(caller).chain(stack) {
                if let Some((hunk, offset)) = place(segments.as_raw(), address) {
                    let _ = write!(place_line, "{}hunk {hunk} +{offset:#x}", if shown == 0 { "" } else { ", " });
                    shown += 1;
                    if shown == 6 {
                        break;
                    }
                } else if shown == 0 && address == caller {
                    let _ = write!(place_line, "{caller:08x} for ");
                }
            }
            place_line.push('\n');
        }
        flush();
        snapshot(&bases, &mut now);
        report(&then, &now, &mut taken, &mut given, &mut out);
        let missing = total(&taken) as i64 - total(&given) as i64;
        if round == 0 {
            total_counted = counted;
            println!("memdiff: run 0 counts {counted} calls: code {code}, missing {missing}");
        } else {
            println!("memdiff: run {failing} of {total_counted}: code {code}, failed {failed}, missing {missing}");
        }
        print!("{place_line}");
        if missing > 0 {
            print!("{out}");
            // Who made each of the largest ranges taken: the last logged
            // call whose block is in it. Frees are not logged, so a block
            // the program freed whose memory another task took since reads
            // as the program's: check the bytes before trusting it.
            // SAFETY: nothing writes the log while nothing is counted.
            let log = unsafe { &(&(*fault).log)[..((*fault).logged as usize).min(LOGGED)] };
            for &(start, length) in taken.iter().take(LISTED) {
                let end = start as u64 + length as u64;
                if let Some(entry) = log.iter().rev().find(|entry| (start as u64..end).contains(&(entry[0] as u64))) {
                    let mut line = format!("memdiff:   {start:08x} made by a call of {} bytes at {:08x}", entry[1], entry[0]);
                    for (label, address) in [("from", entry[2]), ("in", entry[3])] {
                        match place(segments.as_raw(), address) {
                            Some((hunk, offset)) => { let _ = write!(line, " {label} hunk {hunk} +{offset:#x}"); }
                            None if address != 0 => { let _ = write!(line, " {label} {address:08x}"); }
                            None => {}
                        }
                    }
                    println!("{line}");
                } else {
                    println!("memdiff:   {start:08x} made by no counted call: another task's, such as a handler's");
                }
            }
        }
        drop(segments);
        if round > 0 && failed == 0 {
            println!("memdiff: run {failing} failed nothing: done");
            break;
        }
        round += 1;
    }
    let forbidden = bases.exec.Forbid();
    // SAFETY: under Forbid; each vector is put back only if it is still the
    // patch, since something patched over it would otherwise be cut off.
    let kept = unsafe {
        let mut kept = false;
        for (index, (&(offset, _), &patch)) in PATCHED.iter().zip(&patches).enumerate() {
            let current = amiga_sys::exec::SetFunction(bases.exec.as_raw(), base.cast(), offset, (*fault).old[index] as *const _);
            if current as *const core::ffi::c_void != patch {
                amiga_sys::exec::SetFunction(bases.exec.as_raw(), base.cast(), offset, current);
                kept = true;
            }
        }
        kept
    };
    bases.exec.Permit(forbidden);
    if kept {
        // The patches stay in use, so their code must stay loaded.
        println!("memdiff: another program patched the same functions; waiting for ever");
        bases.exec.Wait(0);
    }
}

/// One task as `hang` saw it.
struct Seen {
    name: [u8; 32],
    kind: u8,
    state: u8,
    forbid: i8,
    disable: i8,
    waits: u32,
    has: u32,
    stack: u32,
    /// Code addresses on its stack, newest first: a Shell command's or the ROM's.
    code: [u32; 24],
    found: usize,
}

/// `memdiff hang TICKS FILE`: every TICKS ticks, writes FILE.0 or FILE.1
/// in turn, afresh, with
/// each task's state, the signals it waits for and has, its Forbid and
/// Disable counts, and the code addresses on its stack, newest first: as
/// command, hunk and offset in a Shell command's code, or the address in
/// ROM. Start it with `Run` before a program that may hang; what the newer
/// file holds when the program stops is where each task waits. Nothing is written while
/// task switching stays forbidden: that, too, says where it hangs.
fn hang(ticks: u32, path: &str) {
    const ROM: core::ops::Range<u32> = 0x00f8_0000..0x0100_0000;
    let dos = Dos::open(37).expect("dos");
    // Room for everything, made before Forbid: nothing allocates under it.
    let mut seen: Vec<Seen> = Vec::with_capacity(96);
    // Each hunk of each Shell command: start, end, command, hunk number.
    let mut code: Vec<(u32, u32, [u8; 32], u32)> = Vec::with_capacity(512);
    let mut text = String::with_capacity(64 * 1024);
    let name_of = |name: *const u8| {
        let mut out = [0u8; 32];
        if !name.is_null() {
            // SAFETY: a node or command name, NUL-terminated or cut to fit.
            let bytes = unsafe { CStr::from_ptr(name.cast()) }.to_bytes();
            out[..bytes.len().min(31)].copy_from_slice(&bytes[..bytes.len().min(31)]);
        }
        out
    };
    let show = |name: &[u8; 32]| String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(32)]).into_owned();
    for round in 1u32.. {
        dos.Delay(ticks);
        seen.clear();
        code.clear();
        let base = amiga_sys::exec_base() as *const t::ExecBase;
        // SAFETY: under Forbid no task starts, ends or changes lists while
        // they are read; each task's stack lies between its saved stack
        // pointer and the top exec keeps for it. Nothing here allocates.
        let (forbid, disable) = unsafe {
            amiga_sys::exec::Forbid(base as *mut _);
            let mut tasks = [core::ptr::null::<t::Task>(); 96];
            let mut count = 0;
            for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
                let mut node = (*list).lh_Head as *const t::Node;
                while !(*node).ln_Succ.is_null() && count < tasks.len() {
                    tasks[count] = node as *const t::Task;
                    count += 1;
                    node = (*node).ln_Succ;
                }
            }
            for &task in &tasks[..count] {
                if (*task).tc_Node.ln_Type != t::NT_PROCESS as u8 {
                    continue;
                }
                let cli = (((*(task as *const t::Process)).pr_CLI.0 as u32) << 2) as *const t::CommandLineInterface;
                if cli.is_null() {
                    continue;
                }
                let command = (((*cli).cli_CommandName.0 as u32) << 2) as *const u8;
                let mut name = [0u8; 32];
                if !command.is_null() {
                    let length = (*command as usize).min(31);
                    name[..length].copy_from_slice(std::slice::from_raw_parts(command.add(1), length));
                }
                let mut segment = ((*cli).cli_Module.0 as u32) << 2;
                let mut hunk = 0;
                while segment != 0 && hunk < 64 && code.len() < code.capacity() {
                    // A segment is its length in bytes, the next segment, then code.
                    code.push((segment + 4, segment - 4 + *((segment - 4) as *const u32), name, hunk));
                    segment = *(segment as *const u32) << 2;
                    hunk += 1;
                }
            }
            for &task in &tasks[..count] {
                let mut one = Seen {
                    name: name_of((*task).tc_Node.ln_Name as *const u8),
                    kind: (*task).tc_Node.ln_Type,
                    state: (*task).tc_State,
                    forbid: (*task).tc_TDNestCnt,
                    disable: (*task).tc_IDNestCnt,
                    waits: (*task).tc_SigWait,
                    has: (*task).tc_SigRecvd,
                    stack: (*task).tc_SPReg as u32,
                    code: [0; 24],
                    found: 0,
                };
                let (mut at, top) = ((*task).tc_SPReg as u32, (*task).tc_SPUpper as u32);
                while at + 4 <= top && at < one.stack + 16384 && one.found < one.code.len() {
                    let value = core::ptr::read_unaligned(at as *const u32);
                    if value & 1 == 0 && (ROM.contains(&value) || code.iter().any(|&(start, end, _, _)| (start..end).contains(&value))) {
                        one.code[one.found] = value;
                        one.found += 1;
                    }
                    at += 2;
                }
                seen.push(one);
            }
            let nest = ((*base).TDNestCnt, (*base).IDNestCnt);
            amiga_sys::exec::Permit(base as *mut _);
            nest
        };
        text.clear();
        let _ = writeln!(text, "memdiff hang: round {round}, exec Forbid {forbid} Disable {disable}");
        for one in &seen {
            let _ = write!(text, "{:?} type {} state {} waits {:#010x} has {:#010x} forbid {} disable {} sp {:08x}:",
                show(&one.name), one.kind, one.state, one.waits, one.has, one.forbid, one.disable, one.stack);
            for &address in &one.code[..one.found] {
                match code.iter().find(|&&(start, end, _, _)| (start..end).contains(&address)) {
                    Some((start, _, command, hunk)) => { let _ = write!(text, " {}:{hunk}+{:#x}", show(command), address - start); }
                    None => { let _ = write!(text, " rom:{address:06x}"); }
                }
            }
            text.push('\n');
        }
        // Two files in turn: one is whole if the system stops in a write.
        if let Err(error) = std::fs::write(format!("{path}.{}", round % 2), &text) {
            eprintln!("memdiff: hang: {path}: {error}");
            return;
        }
    }
}

/// The check that `fail` finds what a failure path leaves behind: the first
/// block is freed only when the second allocation succeeds, as in a program
/// whose failure path is broken.
fn leak() {
    let base = amiga_sys::exec_base();
    // SAFETY: plain allocations, freed with the size they were made with.
    unsafe {
        let first = amiga_sys::exec::AllocMem(base, 4096, t::MEMF_ANY);
        let second = amiga_sys::exec::AllocMem(base, 4096, t::MEMF_ANY);
        if first.is_null() || second.is_null() {
            println!("memdiff: leak: an allocation failed");
            return;
        }
        amiga_sys::exec::FreeMem(base, second, 4096);
        amiga_sys::exec::FreeMem(base, first, 4096);
    }
}

/// Writes what was free in `then` and is allocated in `now`.
/// What the switch hooks keep while `time` runs a program.
struct Clock {
    /// timer.device's base, for `ReadEClock`.
    timer: usize,
    /// The E-Clock when this process last got the CPU.
    launched: t::EClockVal,
    /// E-Clock ticks this process had the CPU in slices that have ended.
    spent: u64,
}

static mut CLOCK: Clock = Clock { timer: 0, launched: t::EClockVal { ev_hi: 0, ev_lo: 0 }, spent: 0 };

fn ticks(value: t::EClockVal) -> u64 {
    (value.ev_hi as u64) << 32 | value.ev_lo as u64
}

/// Exec calls this when this process gets the CPU.
extern "C" fn launched() {
    // SAFETY: exec calls the hooks of this process only, one at a time, and
    // `time` changes the clock only with interrupts disabled. ReadEClock may
    // be called from interrupts.
    unsafe {
        let clock = &raw mut CLOCK;
        amiga_sys::timer::ReadEClock((*clock).timer as _, &raw mut (*clock).launched);
    }
}

/// Exec calls this when this process loses the CPU.
extern "C" fn switched() {
    // SAFETY: as for `launched`.
    unsafe {
        let clock = &raw mut CLOCK;
        let mut now = t::EClockVal { ev_hi: 0, ev_lo: 0 };
        amiga_sys::timer::ReadEClock((*clock).timer as _, &mut now);
        (*clock).spent = (*clock).spent.wrapping_add(ticks(now).wrapping_sub(ticks((*clock).launched)));
    }
}

// Exec's hooks: every register is kept, since exec's dispatcher calls them.
#[unsafe(naked)]
unsafe extern "C" fn launch_hook() {
    core::arch::naked_asm!(
        "movem.l %d0-%d7/%a0-%a6,-(%sp)",
        "jsr {hook}",
        "movem.l (%sp)+,%d0-%d7/%a0-%a6",
        "rts",
        hook = sym launched,
    );
}

#[unsafe(naked)]
unsafe extern "C" fn switch_hook() {
    core::arch::naked_asm!(
        "movem.l %d0-%d7/%a0-%a6,-(%sp)",
        "jsr {hook}",
        "movem.l (%sp)+,%d0-%d7/%a0-%a6",
        "rts",
        hook = sym switched,
    );
}

/// Seconds, to the microsecond, of `ticks` E-Clock ticks at `rate` a second.
fn seconds(ticks: u64, rate: u32) -> String {
    let micros = ticks * 1_000_000 / rate.max(1) as u64;
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

fn time(runs: u32, program: &str, words: &[&str]) {
    let exec = Exec::open(37).expect("exec");
    let dos = Dos::open(37).expect("dos");
    let Some(port) = exec.CreateMsgPort() else {
        println!("memdiff: no memory for a port");
        return;
    };
    let Some(request) = exec.CreateIORequest(port) else {
        println!("memdiff: no memory for a timer request");
        return;
    };
    let timer = match exec.OpenDevice(amiga_sys::timer::Unit::EClock, request) {
        Ok(timer) => timer,
        Err(error) => {
            println!("memdiff: timer.device open error {error}");
            return;
        }
    };
    let mut scratch = t::EClockVal { ev_hi: 0, ev_lo: 0 };
    let rate = timer.device().ReadEClock(&mut scratch);
    let program = std::ffi::CString::new(program).expect("program");
    let line = format!("{}\n", shell_line(words));
    let clock = &raw mut CLOCK;
    // SAFETY: nothing runs the hooks yet.
    unsafe { (*clock).timer = timer.device().as_raw() as usize };
    // SAFETY: FindTask(NULL) is this process, which lives through `time`.
    let task = unsafe { amiga_sys::exec::FindTask(exec.as_raw(), core::ptr::null()) };
    let (mut walls, mut cpus) = (Vec::with_capacity(runs as usize), Vec::with_capacity(runs as usize));
    for run in 1..=runs {
        // SAFETY: the file is a program, run once from this load.
        let segments = match unsafe { dos.LoadSeg(&program) } {
            Ok(segments) => segments,
            Err(_) => {
                println!("memdiff: cannot load {}", program.to_string_lossy());
                return;
            }
        };
        // SAFETY: exec reads the hooks and flags of this task only in its
        // dispatcher, which interrupts being disabled keeps out. The hooks
        // are set from just before the program runs until just after, with
        // nothing that can end this program between: they are this code's.
        let (old, start) = unsafe {
            let disabled = exec.Disable();
            let old = ((*task).tc_Flags, (*task).tc_Switch, (*task).tc_Launch);
            (*clock).spent = 0;
            amiga_sys::timer::ReadEClock((*clock).timer as _, &raw mut (*clock).launched);
            let start = ticks((*clock).launched);
            (*task).tc_Switch = Some(switch_hook);
            (*task).tc_Launch = Some(launch_hook);
            (*task).tc_Flags |= (t::TF_SWITCH | t::TF_LAUNCH) as u8;
            exec.Enable(disabled);
            (old, start)
        };
        // SAFETY: the segments are a program that returns to RunCommand; the
        // line ends with a newline, as RunCommand wants.
        let code = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as i32) };
        // SAFETY: as above.
        let (wall, cpu) = unsafe {
            let disabled = exec.Disable();
            let mut now = t::EClockVal { ev_hi: 0, ev_lo: 0 };
            amiga_sys::timer::ReadEClock((*clock).timer as _, &mut now);
            (*task).tc_Flags = old.0;
            (*task).tc_Switch = old.1;
            (*task).tc_Launch = old.2;
            let cpu = (*clock).spent.wrapping_add(ticks(now).wrapping_sub(ticks((*clock).launched)));
            exec.Enable(disabled);
            (ticks(now).wrapping_sub(start), cpu)
        };
        drop(segments);
        println!(
            "memdiff: time run {run}: wall {} s, cpu {} s ({}%), code {code}",
            seconds(wall, rate),
            seconds(cpu, rate),
            cpu * 100 / wall.max(1)
        );
        walls.push(wall);
        cpus.push(cpu);
    }
    walls.sort_unstable();
    cpus.sort_unstable();
    let middle = walls.len() / 2;
    println!(
        "memdiff: time {runs} runs, E-Clock {rate} Hz: wall min {} median {} max {} s, cpu min {} median {} max {} s",
        seconds(walls[0], rate),
        seconds(walls[middle], rate),
        seconds(walls[walls.len() - 1], rate),
        seconds(cpus[0], rate),
        seconds(cpus[middle], rate),
        seconds(cpus[cpus.len() - 1], rate)
    );
}

fn report(then: &Record, now: &Record, taken: &mut Vec<(u32, u32)>, given: &mut Vec<(u32, u32)>, out: &mut String) {
    subtract(&then.free, &now.free, taken);
    subtract(&now.free, &then.free, given);
    out.clear();
    let _ = writeln!(
        out,
        "memdiff: free {} then, {} now: {} bytes taken in {} ranges, {} given back in {}",
        total(&then.free),
        total(&now.free),
        total(taken),
        taken.len(),
        total(given),
        given.len()
    );
    out.push_str(&then.notes);
    out.push_str(&now.notes);
    taken.sort_unstable_by_key(|&(start, length)| (std::cmp::Reverse(length), start));
    for &(start, length) in taken.iter().take(LISTED) {
        let end = start as u64 + length as u64;
        let _ = write!(out, "{start:08x} {length:6} ");
        if !owned(out, &now.owners, start, end) {
            let count = length.min(12);
            for i in 0..count {
                // SAFETY: plain memory with no MMU: reading it has no effect,
                // and it is read only to be shown.
                let _ = write!(out, "{:02x}", unsafe { std::ptr::read_volatile((start + i) as *const u8) });
            }
            out.push(' ');
            for i in 0..length.min(16) {
                // SAFETY: as above.
                let byte = unsafe { std::ptr::read_volatile((start + i) as *const u8) };
                out.push(if (0x20..0x7f).contains(&byte) { byte as char } else { '.' });
            }
        }
        out.push('\n');
    }
    if taken.len() > LISTED {
        let _ = writeln!(out, "and {} more ranges", taken.len() - LISTED);
    }
}

/// Removes the public port when the watcher ends, even by a panic.
struct Public<'a>(amiga_sys::exec::MsgPort<'a>, &'a Exec);

impl Drop for Public<'_> {
    fn drop(&mut self) {
        // SAFETY: the port was added by `watch` and is removed once, before
        // it is deleted.
        unsafe { self.1.RemPort(self.0.as_raw().as_ptr()) };
    }
}

fn watch(path: &str) {
    let bases = Bases {
        exec: Exec::open(37).expect("exec"),
        graphics: Graphics::open(37).expect("graphics"),
        intuition: Intuition::open(37).expect("intuition"),
    };
    let dos = Dos::open(37).expect("dos");
    let port = bases.exec.CreateMsgPort().expect("port");
    // SAFETY: the port is new and not yet public; its name is static.
    unsafe {
        let raw = port.as_raw().as_ptr();
        (*raw).mp_Node.ln_Name = PORT.as_ptr() as *mut _;
        (*raw).mp_Node.ln_Pri = 0;
        bases.exec.AddPort(raw);
    }
    let _public = Public(port, &bases.exec);
    let (mut then, mut now) = (Record::new(), Record::new());
    let (mut taken, mut given) = (Vec::with_capacity(8192), Vec::with_capacity(8192));
    let mut out = String::with_capacity(16 * 1024);
    snapshot(&bases, &mut then);
    loop {
        let signals = bases.exec.Wait(t::SIGBREAKF_CTRL_C | t::SIGBREAKF_CTRL_F);
        if signals & t::SIGBREAKF_CTRL_C != 0 {
            return;
        }
        // Lets the command that signalled end first.
        dos.Delay(150);
        snapshot(&bases, &mut now);
        report(&then, &now, &mut taken, &mut given, &mut out);
        let _ = std::fs::write(path, out.as_bytes());
    }
}

/// Signals the watcher.
fn signal(signals: u32) {
    let exec = Exec::open(37).expect("exec");
    let forbidden = exec.Forbid();
    let found = exec.FindPort(PORT);
    if let Some(port) = found {
        // SAFETY: task switching is forbidden, so the port and its task are
        // still there.
        unsafe { exec.Signal((*port.as_ptr()).mp_SigTask as *mut t::Task, signals) };
    }
    exec.Permit(forbidden);
    if found.is_none() {
        eprintln!("memdiff: no watcher");
        std::process::exit(20);
    }
}

/// The Shell line that gives the command `words` as its arguments: a word
/// that is empty or holds a space, tab or quote goes in quotes, with `*` and
/// `"` escaped as the Shell reads them. Other words go as they are, so a
/// redirection such as `>NIL:` still works.
fn shell_line(words: &[&str]) -> String {
    let mut line = String::new();
    for word in words {
        if !line.is_empty() {
            line.push(' ');
        }
        if word.is_empty() || word.contains([' ', '\t', '"']) {
            line.push('"');
            for c in word.chars() {
                if matches!(c, '"' | '*') {
                    line.push('*');
                }
                line.push(c);
            }
            line.push('"');
        } else {
            line.push_str(word);
        }
    }
    line
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["watch", path] => watch(path),
        ["take"] => signal(t::SIGBREAKF_CTRL_F),
        ["run", ref command @ ..] if !command.is_empty() => run(&shell_line(command)),
        ["stop"] => signal(t::SIGBREAKF_CTRL_C),
        ["leak"] => leak(),
        ["sleep", ticks] => match ticks.parse::<i32>() {
            Ok(ticks) if ticks >= 0 => Dos::open(37).expect("dos").Delay(ticks as _),
            _ => {
                eprintln!("memdiff: sleep takes a number of ticks");
                std::process::exit(20);
            }
        },
        ["time", "-n", count, ref rest @ ..] if !rest.is_empty() => match count.parse::<u32>() {
            Ok(runs) if runs > 0 => time(runs, rest[0], &rest[1..]),
            _ => {
                eprintln!("memdiff: -n takes a number from 1");
                std::process::exit(20);
            }
        },
        ["time", ref rest @ ..] if !rest.is_empty() => time(1, rest[0], &rest[1..]),
        [mode @ ("fail" | "starve"), ref rest @ ..] if !rest.is_empty() => {
            let (from, rest) = match rest[0].strip_prefix('+').map(str::parse::<u32>) {
                Some(Ok(from)) if from > 0 && rest.len() > 1 => (from, &rest[1..]),
                Some(_) => {
                    eprintln!("memdiff: +N takes a number from 1, then a program");
                    std::process::exit(20);
                }
                None => (1, rest),
            };
            fault(mode == "starve", from, rest[0], &rest[1..]);
        }
        ["hang", ticks, path] => match ticks.parse::<u32>() {
            Ok(ticks) if ticks > 0 => hang(ticks, path),
            _ => {
                eprintln!("memdiff: hang takes a number of ticks from 1, then a file");
                std::process::exit(20);
            }
        },
        ["who", start, length] => match (u32::from_str_radix(start, 16), length.parse()) {
            (Ok(start), Ok(length)) => who(start, length),
            _ => {
                eprintln!("memdiff: who takes a hexadecimal address and a length");
                std::process::exit(20);
            }
        },
        _ => {
            eprintln!("usage: memdiff watch FILE | take | stop | who ADDRESS LENGTH | run COMMAND | fail [+N] PROGRAM ARGS | starve [+N] PROGRAM ARGS | time [-n N] PROGRAM ARGS | sleep TICKS | hang TICKS FILE");
            std::process::exit(20);
        }
    }
}
