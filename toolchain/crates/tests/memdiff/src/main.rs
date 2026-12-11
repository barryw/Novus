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
//! `memdiff timers ROUNDS EVERY KINDS` waits about a tick ROUNDS times in each
//! of the ways KINDS names (`d` Delay, `v` UNIT_VBLANK, `m` UNIT_MICROHZ) and
//! prints the round every EVERY rounds: a wait that never ends stops the output.
//! `memdiff hang TICKS FILE` writes FILE.0 or FILE.1 every TICKS ticks with where
//! each task waits: started with `Run` before a program that may hang.
//! `memdiff vhang FRAMES FILE` does the same every FRAMES vertical blanks,
//! woken by an interrupt server so that it keeps no timer request pending,
//! and adds the requests on timer.device's own lists. It writes FILE.1,
//! FILE.2 and so on, one file for each look.
//! `memdiff vhang FRAMES FILE CLI` looks only when the process of Shell
//! number CLI has waited FRAMES vertical blanks without once getting the CPU
//! (a launch hook counts), so that nothing else in the system wakes until
//! that process stops. `memdiff vhang FRAMES RAM:w CLI KICK` keeps its looks
//! in RAM: and, after KICK looks in a row at one stop, writes the first and
//! the last of them to SYS:w.kickN: whether that write ends the stop tells
//! whether the stop waits on SYS:'s handler.
//! `memdiff munge [--yield] PROGRAM ARGS` runs PROGRAM on this process as MungWall
//! would: every freed block is filled with $DEADBEEF and held back from reuse
//! for a while, every new block not asked to be cleared is filled with
//! $ABADCAFE, system-wide. A base or function pointer read from freed memory
//! then faults where it is used, and a write to freed memory is reported with
//! the code that freed the block. A message sent to a port in a freed block is
//! reported with its sender, and a block freed with a public port or semaphore
//! still listed in it with who freed it; that block is kept as it was. Any
//! report makes the exit code 20. Opens and closes of libraries and devices
//! are counted per task, except those a library or device makes from its
//! own code (an expunge closing what it opened): a close by a task that has
//! no open of that base left, or one that leaves the program with more
//! closes than opens of it, is noted with its caller, the name and
//! lib_OpenCnt. A close of a base no longer listed (expunged) is not
//! passed on, and is reported with every open and close of that base:
//! that report makes the exit code 20, as does a Signal, or a message to a
//! signalling port, for a task that is neither running nor on exec's ready
//! or waiting list (one that has ended), and a Permit with task switching
//! not forbidden, which is not passed on. With `--yield` each munged free also ends
//! the freeing task's turn, as a quantum running out there would, which
//! opens the windows between two tasks that a race needs.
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

/// What the munge patches keep. Changed under Forbid, by the patches only
/// while `armed`, and by `munge` only while not.
#[repr(C)]
struct Munge {
    /// Nonzero while blocks are munged and held.
    armed: u32,
    /// Nonzero to switch tasks after each block munged, as a quantum that
    /// ran out there would: `--yield`.
    yields: u32,
    /// AllocMem, FreeMem and AvailMem as they were.
    old_alloc: u32,
    old_free: u32,
    old_avail: u32,
    /// PutMsg and ReplyMsg as they were.
    old_put: u32,
    old_reply: u32,
    /// Calls seen, held, and passed on unmunged.
    allocs: u32,
    frees: u32,
    held_total: u32,
    /// Blocks held: the oldest's index in `ring`, how many, their bytes.
    head: u32,
    count: u32,
    bytes: u32,
    /// Blocks found written after their free; the first `REPORTS` are in `report`.
    reports: u32,
    /// The program's code, where a free's caller is looked for on its stack.
    text_start: u32,
    text_end: u32,
    /// Each: block, size, offset of the first changed long word, its value,
    /// changed long words, freeing task, the free's return address, the
    /// first address in the program's code above that on the stack, and
    /// the freeing task's name, its first 12 bytes.
    report: [[u32; 12]; REPORTS],
    /// Blocks freed with a node still on exec's public port or semaphore
    /// list in them, kept as they were and never freed; the first `REPORTS`
    /// are in `listed`.
    lists: u32,
    /// Each: block, size, the node, 0 for a port or 1 for a semaphore, the
    /// freeing task, FreeMem's return address, the node's name pointer.
    listed: [[u32; 8]; REPORTS],
    /// Messages sent to a port in a freed block; the first `REPORTS` are in `sent`.
    sends: u32,
    /// Each: port, message, sending task, PutMsg's or ReplyMsg's return
    /// address, the first address in the program's code above that on the
    /// stack, and the sending task's name, its first 12 bytes.
    sent: [[u32; 8]; REPORTS],
    /// Each held block: block, size, freeing task, return address, program
    /// address, and the freeing task's name, its first 12 bytes. Last: the
    /// patches reach every other field with a 16-bit displacement.
    ring: [[u32; 8]; HELD],
}

const _: () = assert!(core::mem::offset_of!(Munge, ring) < 0x8000, "the patches reach fields before the ring with 16-bit displacements");

/// Freed blocks held back from reuse, at most: a power of two.
const HELD: usize = 1024;
/// Bytes held at most.
const HELD_BYTES: u32 = 8 << 20;
/// Reports kept.
const REPORTS: usize = 32;
/// What a freed block is filled with: odd, so a library base, function or
/// vector read from it faults when called through.
const FREED: u32 = 0xdead_beef;
/// What a new block not asked to be cleared is filled with.
const FRESH: u32 = 0xabad_cafe;

static mut MUNGE: Munge = Munge {
    armed: 0, yields: 0, old_alloc: 0, old_free: 0, old_avail: 0, old_put: 0, old_reply: 0, allocs: 0, frees: 0, held_total: 0, head: 0, count: 0, bytes: 0,
    reports: 0, text_start: 0, text_end: 0, report: [[0; 12]; REPORTS], ring: [[0; 8]; HELD],
    lists: 0, listed: [[0; 8]; REPORTS], sends: 0, sent: [[0; 8]; REPORTS],
};

/// AllocMem's patch: fills a block not asked to be cleared with `FRESH`.
/// When memory runs out it frees every held block, checking each, and asks
/// again: to the program, held blocks are free memory.
#[unsafe(naked)]
unsafe extern "C" fn munge_alloc_mem() {
    core::arch::naked_asm!(
        "movem.l %d1-%d4/%a0-%a2,-(%sp)",
        "move.l %d0,%d2",
        "move.l %d1,%d3",
        "lea {munge},%a2",
        "move.l ({allocs},%a2),%d1",
        "addq.l #1,%d1",
        "move.l %d1,({allocs},%a2)",
        "move.l %d3,%d1",
        "move.l ({old_alloc},%a2),%a0",
        "jsr (%a0)",
        "tst.l %d0",
        "bne 4f",
        "tst.l ({count},%a2)",
        "beq 2f",
        "add.b #1,({nest},%a6)",
        "3:",
        "jsr {evict}",
        "tst.l ({count},%a2)",
        "bne 3b",
        "jsr (-138,%a6)",
        "move.l %d2,%d0",
        "move.l %d3,%d1",
        "move.l ({old_alloc},%a2),%a0",
        "jsr (%a0)",
        "tst.l %d0",
        "beq 2f",
        "4:",
        "tst.l ({armed},%a2)",
        "beq 2f",
        "btst #16,%d3",
        "bne 2f",
        "move.l %d0,%a0",
        "addq.l #3,%d2",
        "lsr.l #2,%d2",
        "beq 2f",
        "move.l #{fresh},%d1",
        "1:",
        "move.l %d1,(%a0)+",
        "subq.l #1,%d2",
        "bne 1b",
        "2:",
        "movem.l (%sp)+,%d1-%d4/%a0-%a2",
        "rts",
        munge = sym MUNGE,
        evict = sym munge_evict,
        allocs = const core::mem::offset_of!(Munge, allocs),
        count = const core::mem::offset_of!(Munge, count),
        nest = const core::mem::offset_of!(t::ExecBase, TDNestCnt),
        armed = const core::mem::offset_of!(Munge, armed),
        old_alloc = const core::mem::offset_of!(Munge, old_alloc),
        fresh = const FRESH,
    )
}

/// Frees the oldest held block, first checking it still holds `FREED`
/// throughout and reporting it if not. In: A2 `MUNGE`, A6 ExecBase, under
/// Forbid, at least one block held. Changes D0-D1, D4, A0-A1.
#[unsafe(naked)]
unsafe extern "C" fn munge_evict() {
    core::arch::naked_asm!(
        "movem.l %d2-%d3/%a3,-(%sp)",
        "move.l ({head},%a2),%d4",
        "lsl.l #5,%d4",
        "lea ({ring},%a2),%a3",
        "adda.l %d4,%a3",
        "move.l (%a3),%a0",
        "move.l (4,%a3),%d3",
        "lsr.l #2,%d3",
        "moveq #0,%d4",
        "moveq #0,%d0",
        "move.l %d0,%a1",
        "move.l #{freed},%d1",
        "1:",
        "move.l (%a0)+,%d0",
        "cmp.l %d0,%d1",
        "beq 2f",
        "addq.l #1,%d4",
        "move.l %a1,%d0",
        "bne 2f",
        "lea (-4,%a0),%a1",
        "2:",
        "subq.l #1,%d3",
        "bne 1b",
        "tst.l %d4",
        "beq 3f",
        "move.l ({reports},%a2),%d0",
        "addq.l #1,%d0",
        "move.l %d0,({reports},%a2)",
        "subq.l #1,%d0",
        "cmpi.l #{report_max},%d0",
        "bcc 3f",
        // 48 bytes a report.
        "move.l %d0,%d1",
        "lsl.l #5,%d0",
        "lsl.l #4,%d1",
        "add.l %d1,%d0",
        "lea ({report},%a2),%a0",
        "adda.l %d0,%a0",
        "move.l (%a3),(%a0)",
        "move.l (4,%a3),(4,%a0)",
        "move.l %a1,%d0",
        "sub.l (%a3),%d0",
        "move.l %d0,(8,%a0)",
        "move.l (%a1),(12,%a0)",
        "move.l %d4,(16,%a0)",
        "move.l (8,%a3),(20,%a0)",
        "move.l (12,%a3),(24,%a0)",
        "move.l (16,%a3),(28,%a0)",
        "move.l (20,%a3),(32,%a0)",
        "move.l (24,%a3),(36,%a0)",
        "move.l (28,%a3),(40,%a0)",
        "3:",
        "move.l (%a3),%a1",
        "move.l (4,%a3),%d0",
        "move.l ({old_free},%a2),%a0",
        "jsr (%a0)",
        "move.l ({head},%a2),%d0",
        "addq.l #1,%d0",
        "move.l #{mask},%d1",
        "and.l %d1,%d0",
        "move.l %d0,({head},%a2)",
        "move.l ({count},%a2),%d0",
        "subq.l #1,%d0",
        "move.l %d0,({count},%a2)",
        "move.l ({bytes},%a2),%d0",
        "sub.l (4,%a3),%d0",
        "move.l %d0,({bytes},%a2)",
        "movem.l (%sp)+,%d2-%d3/%a3",
        "rts",
        head = const core::mem::offset_of!(Munge, head),
        count = const core::mem::offset_of!(Munge, count),
        bytes = const core::mem::offset_of!(Munge, bytes),
        reports = const core::mem::offset_of!(Munge, reports),
        report = const core::mem::offset_of!(Munge, report),
        ring = const core::mem::offset_of!(Munge, ring),
        old_free = const core::mem::offset_of!(Munge, old_free),
        report_max = const REPORTS,
        mask = const HELD - 1,
        freed = const FREED,
    )
}

/// FreeMem's patch: fills the block with `FREED` and holds it, freeing the
/// oldest held block when there is no room. A block that holds the caller's
/// stack, its task or the code that called is passed on as it is: exec
/// frees a task's own memory as the task ends, and goes on using it.
#[unsafe(naked)]
unsafe extern "C" fn munge_free_mem() {
    core::arch::naked_asm!(
        // Room for the address to go on to, then the registers used.
        "subq.l #4,%sp",
        "movem.l %d0-%d4/%a0-%a3,-(%sp)",
        "lea {munge},%a2",
        "move.l ({frees},%a2),%d4",
        "addq.l #1,%d4",
        "move.l %d4,({frees},%a2)",
        "tst.l ({armed},%a2)",
        "beq 8f",
        "move.l %a1,%d2",
        "beq 8f",
        "move.l %d0,%d3",
        "beq 8f",
        "moveq #7,%d4",
        "and.l %d2,%d4",
        "bne 8f",
        "addq.l #7,%d3",
        "moveq #-8,%d4",
        "and.l %d4,%d3",
        "move.l %sp,%d4",
        "sub.l %d2,%d4",
        "cmp.l %d3,%d4",
        "bcs 8f",
        "move.l ({this_task},%a6),%d4",
        "sub.l %d2,%d4",
        "cmp.l %d3,%d4",
        "bcs 8f",
        "move.l (40,%sp),%d4",
        "sub.l %d2,%d4",
        "cmp.l %d3,%d4",
        "bcs 8f",
        // Nor code still to run: a return address into the block in the
        // 256 bytes of stack above, as when a detached program unloads its
        // own code under Forbid and goes on to its end in it. A return
        // address follows a JSR or BSR; other pointers into the block, as
        // the block's own address, do not count.
        "lea (44,%sp),%a0",
        "move.l #128,%d1",
        "19:",
        "move.l (%a0),%d4",
        "lea (2,%a0),%a0",
        "move.l %d4,%d0",
        "sub.l %d2,%d0",
        "cmp.l %d3,%d0",
        "bcc 20f",
        "btst #0,%d4",
        "bne 20f",
        "move.l %d4,%a1",
        // JSR (An)
        "move.w (-2,%a1),%d0",
        "lsr.w #3,%d0",
        "cmpi.w #0x09d2,%d0",
        "beq 8f",
        // BSR.B
        "move.b (-2,%a1),%d0",
        "cmpi.b #0x61,%d0",
        "beq 8f",
        // BSR.W, JSR abs.W, JSR (d16,An), JSR (d8,An,Xn)
        "move.w (-4,%a1),%d0",
        "cmpi.w #0x6100,%d0",
        "beq 8f",
        "cmpi.w #0x4eb8,%d0",
        "beq 8f",
        "lsr.w #3,%d0",
        "cmpi.w #0x09d5,%d0",
        "beq 8f",
        "cmpi.w #0x09d6,%d0",
        "beq 8f",
        // JSR abs.L, BSR.L
        "move.w (-6,%a1),%d0",
        "cmpi.w #0x4eb9,%d0",
        "beq 8f",
        "cmpi.w #0x61ff,%d0",
        "beq 8f",
        "20:",
        "subq.l #1,%d1",
        "bne 19b",
        // Nor a task's structure: RemTask frees it, then reads the memory
        // list in it for what to free next.
        "cmpi.l #{task_size},%d3",
        "bcs 9f",
        "move.l %d2,%a0",
        "move.b ({ln_type},%a0),%d4",
        "cmpi.b #{nt_task},%d4",
        "beq 10f",
        "cmpi.b #{nt_process},%d4",
        "bne 9f",
        "10:",
        "tst.l ({mem_tail},%a0)",
        "beq 8f",
        "9:",
        "add.b #1,({nest},%a6)",
        // A public port or semaphore, a library or a device still listed in
        // the block, or whose name is in it, as a disk library's is in its
        // code: the block is reported and kept as it is, so that the list
        // and what it points to stay whole.
        "moveq #0,%d1",
        "lea ({port_list},%a6),%a0",
        "13:",
        "move.l (%a0),%a0",
        "14:",
        "move.l (%a0),%d4",
        "beq 15f",
        "move.l %a0,%d0",
        "sub.l %d2,%d0",
        "cmp.l %d3,%d0",
        "bcs 16f",
        "move.l ({ln_name},%a0),%d0",
        "sub.l %d2,%d0",
        "cmp.l %d3,%d0",
        "bcs 16f",
        "move.l %d4,%a0",
        "bra 14b",
        "15:",
        "addq.l #1,%d1",
        "lea ({semaphore_list},%a6),%a0",
        "cmpi.l #1,%d1",
        "beq 13b",
        "lea ({lib_list},%a6),%a0",
        "cmpi.l #2,%d1",
        "beq 13b",
        "lea ({device_list},%a6),%a0",
        "cmpi.l #3,%d1",
        "beq 13b",
        "bra 1f",
        "16:",
        "move.l ({lists},%a2),%d4",
        "addq.l #1,%d4",
        "move.l %d4,({lists},%a2)",
        "subq.l #1,%d4",
        "cmpi.l #{report_max},%d4",
        "bcc 17f",
        "lsl.l #5,%d4",
        "lea ({listed},%a2),%a1",
        "adda.l %d4,%a1",
        "move.l %d2,(%a1)",
        "move.l %d3,(4,%a1)",
        "move.l %a0,(8,%a1)",
        "move.l %d1,(12,%a1)",
        "move.l ({this_task},%a6),(16,%a1)",
        "move.l (40,%sp),(20,%a1)",
        "move.l ({ln_name},%a0),(24,%a1)",
        "17:",
        "jsr (-138,%a6)",
        "movem.l (%sp)+,%d0-%d4/%a0-%a3",
        "addq.l #4,%sp",
        "rts",
        // Room: fewer than HELD blocks, and the bytes under the limit.
        "1:",
        "move.l ({count},%a2),%d4",
        "beq 3f",
        "cmpi.l #{held},%d4",
        "bcc 2f",
        "move.l ({bytes},%a2),%d4",
        "add.l %d3,%d4",
        "cmpi.l #{held_bytes},%d4",
        "bls 3f",
        "2:",
        "jsr {evict}",
        "bra 1b",
        "3:",
        "move.l %d2,%a0",
        "move.l %d3,%d4",
        "lsr.l #2,%d4",
        "move.l #{freed},%d1",
        "4:",
        "move.l %d1,(%a0)+",
        "subq.l #1,%d4",
        "bne 4b",
        "move.l ({head},%a2),%d4",
        "add.l ({count},%a2),%d4",
        "move.l #{mask},%d1",
        "and.l %d1,%d4",
        "lsl.l #5,%d4",
        "lea ({ring},%a2),%a0",
        "adda.l %d4,%a0",
        "move.l %d2,(%a0)",
        "move.l %d3,(4,%a0)",
        "move.l ({this_task},%a6),(8,%a0)",
        "move.l (40,%sp),(12,%a0)",
        // The freeing task's name, as much as fits.
        "moveq #0,%d4",
        "move.l %d4,(20,%a0)",
        "move.l %d4,(24,%a0)",
        "move.l %d4,(28,%a0)",
        "move.l ({this_task},%a6),%a1",
        "move.l ({ln_name},%a1),%d1",
        "beq 12f",
        "move.l %d1,%a1",
        "lea (20,%a0),%a3",
        "moveq #12,%d4",
        "11:",
        "move.b (%a1)+,%d1",
        "beq 12f",
        "move.b %d1,(%a3)+",
        "subq.l #1,%d4",
        "bne 11b",
        "12:",
        // The first address in the program's code above the return address.
        "moveq #0,%d1",
        "move.l %d1,(16,%a0)",
        "lea (44,%sp),%a1",
        "move.l #512,%d4",
        "5:",
        "move.l (%a1),%d1",
        "lea (2,%a1),%a1",
        "cmp.l ({text_start},%a2),%d1",
        "bcs 6f",
        "cmp.l ({text_end},%a2),%d1",
        "bcc 6f",
        "move.l %d1,(16,%a0)",
        "bra 7f",
        "6:",
        "subq.l #1,%d4",
        "bne 5b",
        "7:",
        "move.l ({count},%a2),%d4",
        "addq.l #1,%d4",
        "move.l %d4,({count},%a2)",
        "move.l ({bytes},%a2),%d4",
        "add.l %d3,%d4",
        "move.l %d4,({bytes},%a2)",
        "move.l ({held_total},%a2),%d4",
        "addq.l #1,%d4",
        "move.l %d4,({held_total},%a2)",
        // With --yield, Permit switches to the next task ready, as at the
        // end of a quantum: exec's own flag for that, SAR, the sign of
        // SysFlags, which Permit tests.
        "tst.l ({yields},%a2)",
        "beq 18f",
        "bset #7,({sys_flags},%a6)",
        "18:",
        "jsr (-138,%a6)",
        "movem.l (%sp)+,%d0-%d4/%a0-%a3",
        "addq.l #4,%sp",
        "rts",
        // Passed on unmunged, with every register as it came.
        "8:",
        "move.l ({old_free},%a2),(36,%sp)",
        "movem.l (%sp)+,%d0-%d4/%a0-%a3",
        "rts",
        munge = sym MUNGE,
        evict = sym munge_evict,
        frees = const core::mem::offset_of!(Munge, frees),
        armed = const core::mem::offset_of!(Munge, armed),
        head = const core::mem::offset_of!(Munge, head),
        count = const core::mem::offset_of!(Munge, count),
        bytes = const core::mem::offset_of!(Munge, bytes),
        held_total = const core::mem::offset_of!(Munge, held_total),
        ring = const core::mem::offset_of!(Munge, ring),
        text_start = const core::mem::offset_of!(Munge, text_start),
        text_end = const core::mem::offset_of!(Munge, text_end),
        old_free = const core::mem::offset_of!(Munge, old_free),
        this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
        nest = const core::mem::offset_of!(t::ExecBase, TDNestCnt),
        task_size = const size_of::<t::Task>(),
        ln_type = const core::mem::offset_of!(t::Node, ln_Type),
        ln_name = const core::mem::offset_of!(t::Node, ln_Name),
        port_list = const core::mem::offset_of!(t::ExecBase, PortList),
        yields = const core::mem::offset_of!(Munge, yields),
        sys_flags = const core::mem::offset_of!(t::ExecBase, SysFlags),
        semaphore_list = const core::mem::offset_of!(t::ExecBase, SemaphoreList),
        lib_list = const core::mem::offset_of!(t::ExecBase, LibList),
        device_list = const core::mem::offset_of!(t::ExecBase, DeviceList),
        lists = const core::mem::offset_of!(Munge, lists),
        listed = const core::mem::offset_of!(Munge, listed),
        report_max = const REPORTS,
        mem_tail = const core::mem::offset_of!(t::Task, tc_MemEntry) + core::mem::offset_of!(t::List, lh_Tail),
        nt_task = const t::NT_TASK,
        nt_process = const t::NT_PROCESS,
        held = const HELD,
        held_bytes = const HELD_BYTES,
        mask = const HELD - 1,
        freed = const FREED,
    )
}

/// Reports a message sent to a port in a freed block: one that DeleteMsgPort
/// freed is `FREED` in its first long word and in its list's head. In: A0
/// where the return address of PutMsg or ReplyMsg is on the stack, A1 the
/// message, A2 `MUNGE`, A3 the port, A6 ExecBase. Changes D0-D1, A0, A3.
/// Interrupt code sends too: the report is written with interrupts off.
#[unsafe(naked)]
unsafe extern "C" fn munge_sent() {
    core::arch::naked_asm!(
        "cmpi.l #{freed},(%a3)",
        "bne 9f",
        "cmpi.l #{freed},({lh_head},%a3)",
        "bne 9f",
        "move.l %a4,-(%sp)",
        "lea {custom},%a4",
        "move.w #{off},({intena},%a4)",
        "add.b #1,({id_nest},%a6)",
        "move.l ({sends},%a2),%d0",
        "addq.l #1,%d0",
        "move.l %d0,({sends},%a2)",
        "subq.l #1,%d0",
        "cmpi.l #{report_max},%d0",
        "bcc 8f",
        "lsl.l #5,%d0",
        "move.l %a3,%d1",
        "lea ({sent},%a2),%a3",
        "adda.l %d0,%a3",
        "move.l %d1,(%a3)",
        "move.l %a1,(4,%a3)",
        "move.l ({this_task},%a6),(8,%a3)",
        "move.l (%a0)+,(12,%a3)",
        "moveq #0,%d1",
        "move.l %d1,(16,%a3)",
        "move.l #512,%d0",
        "1:",
        "move.l (%a0),%d1",
        "lea (2,%a0),%a0",
        "cmp.l ({text_start},%a2),%d1",
        "bcs 2f",
        "cmp.l ({text_end},%a2),%d1",
        "bcc 2f",
        "move.l %d1,(16,%a3)",
        "bra 3f",
        "2:",
        "subq.l #1,%d0",
        "bne 1b",
        "3:",
        "moveq #0,%d1",
        "move.l %d1,(20,%a3)",
        "move.l %d1,(24,%a3)",
        "move.l %d1,(28,%a3)",
        "move.l ({this_task},%a6),%a0",
        "move.l ({ln_name},%a0),%d1",
        "beq 8f",
        "move.l %d1,%a0",
        "lea (20,%a3),%a3",
        "moveq #12,%d0",
        "4:",
        "move.b (%a0)+,%d1",
        "beq 8f",
        "move.b %d1,(%a3)+",
        "subq.l #1,%d0",
        "bne 4b",
        "8:",
        "sub.b #1,({id_nest},%a6)",
        "bge 7f",
        "move.w #{on},({intena},%a4)",
        "7:",
        "move.l (%sp)+,%a4",
        "9:",
        "rts",
        freed = const FREED,
        lh_head = const core::mem::offset_of!(t::MsgPort, mp_MsgList) + core::mem::offset_of!(t::List, lh_Head),
        custom = const 0x00df_f000u32,
        off = const t::INTF_INTEN,
        on = const t::INTF_SETCLR | t::INTF_INTEN,
        intena = const core::mem::offset_of!(t::Custom, intena),
        id_nest = const core::mem::offset_of!(t::ExecBase, IDNestCnt),
        sends = const core::mem::offset_of!(Munge, sends),
        sent = const core::mem::offset_of!(Munge, sent),
        report_max = const REPORTS,
        this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
        text_start = const core::mem::offset_of!(Munge, text_start),
        text_end = const core::mem::offset_of!(Munge, text_end),
        ln_name = const core::mem::offset_of!(t::Node, ln_Name),
    )
}

/// PutMsg's patch: A0 the port, A1 the message.
#[unsafe(naked)]
unsafe extern "C" fn munge_put_msg() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d2/%a0-%a3,-(%sp)",
        "lea {munge},%a2",
        "move.l ({old_put},%a2),(28,%sp)",
        "tst.l ({armed},%a2)",
        "beq 1f",
        "move.l %a0,%d0",
        "beq 1f",
        "move.l %d0,%a3",
        "lea (32,%sp),%a0",
        "jsr {sent}",
        "move.l (12,%sp),%a3",
        "lea (32,%sp),%a0",
        "jsr {port_task}",
        "1:",
        "movem.l (%sp)+,%d0-%d2/%a0-%a3",
        "rts",
        munge = sym MUNGE,
        sent = sym munge_sent,
        port_task = sym libs_port_task,
        old_put = const core::mem::offset_of!(Munge, old_put),
        armed = const core::mem::offset_of!(Munge, armed),
    )
}

/// ReplyMsg's patch: A1 the message, whose reply port is the one sent to.
#[unsafe(naked)]
unsafe extern "C" fn munge_reply_msg() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d2/%a0-%a3,-(%sp)",
        "lea {munge},%a2",
        "move.l ({old_reply},%a2),(28,%sp)",
        "tst.l ({armed},%a2)",
        "beq 1f",
        "move.l %a1,%d0",
        "beq 1f",
        "move.l ({reply_port},%a1),%d0",
        "beq 1f",
        "move.l %d0,%a3",
        "lea (32,%sp),%a0",
        "jsr {sent}",
        "move.l ({reply_port},%a1),%a3",
        "lea (32,%sp),%a0",
        "jsr {port_task}",
        "1:",
        "movem.l (%sp)+,%d0-%d2/%a0-%a3",
        "rts",
        munge = sym MUNGE,
        sent = sym munge_sent,
        port_task = sym libs_port_task,
        old_reply = const core::mem::offset_of!(Munge, old_reply),
        armed = const core::mem::offset_of!(Munge, armed),
        reply_port = const core::mem::offset_of!(t::Message, mn_ReplyPort),
    )
}

/// What the library balance patches keep: opens and closes of libraries and
/// devices per task, counted from the program's start. Changed under Forbid.
#[repr(C)]
struct Libs {
    /// Nonzero while opens and closes are counted.
    armed: u32,
    /// OpenLibrary, OldOpenLibrary, CloseLibrary, OpenDevice, CloseDevice,
    /// Signal, Permit.
    old: [u32; 7],
    /// Signals to a task that is neither running nor on exec's ready or
    /// waiting list (one that has ended), directly or through a message to
    /// its port; the first `REPORTS` are in `signal`.
    signals: u32,
    /// Each: the task, the signal mask or port, the running task, the
    /// return address of Signal, PutMsg or ReplyMsg, the first program
    /// address above it on the stack, 1 for Signal or 2 for a message, the
    /// running task's name pointer, the ended task's name pointer, then 12
    /// bytes of the running task's name.
    signal: [[u32; 16]; REPORTS],
    /// The tasks there before the program started, but this one: what they
    /// close may have been opened before counting began.
    before: [u32; 64],
    befores: u32,
    /// Task, base, opens less closes.
    held: [[u32; 3]; LIB_HELD],
    helds: u32,
    /// Base, opens less closes by every task not there before.
    totals: [[u32; 2]; LIB_HELD],
    ntotals: u32,
    opens: u32,
    closes: u32,
    reports: u32,
    /// Kind (1 a close by a task with no open of the base left, 2 more
    /// closes than opens of it in all, 3 a close of a base no longer
    /// listed), task, base, caller, the first
    /// program address above it on the stack, lib_OpenCnt before the
    /// close, the opens less closes in all, then 12 bytes of the name.
    /// Kinds 1 and 2 take at most half: an expunged close always has room.
    report: [[u32; 10]; REPORTS],
    /// Base, then 12 bytes of its name, as it was when last opened: an
    /// expunged base's own name is gone.
    names: [[u32; 4]; LIB_HELD],
    nnames: u32,
    /// Every open and close, the last EVENTS of them: 1 open or 2 close,
    /// plus 4 when from library code; task, base, caller, program caller,
    /// lib_OpenCnt after the open or before the close. Entries below
    /// `nevents` (modulo EVENTS) are whole.
    events: [[u32; 6]; EVENTS],
    nevents: u32,
}

const LIB_HELD: usize = 512;
const EVENTS: usize = 4096;

static mut LIBS: Libs = Libs {
    armed: 0, old: [0; 7], signals: 0, signal: [[0; 16]; REPORTS], before: [0; 64], befores: 0, held: [[0; 3]; LIB_HELD], helds: 0, totals: [[0; 2]; LIB_HELD], ntotals: 0,
    opens: 0, closes: 0, reports: 0, report: [[0; 10]; REPORTS], names: [[0; 4]; LIB_HELD], nnames: 0,
    events: [[0; 6]; EVENTS], nevents: 0,
};

/// Adds an open or close to the history. Under Forbid.
///
/// # Safety
/// The caller holds Forbid.
unsafe fn libs_event(event: [u32; 6]) {
    // SAFETY: under Forbid no other task writes the history.
    unsafe {
        let state = &raw mut LIBS;
        let at = (*state).nevents as usize % EVENTS;
        (*state).events[at] = event;
        core::ptr::write_volatile(&raw mut (*state).nevents, (*state).nevents.wrapping_add(1));
    }
}

/// The first 12 bytes of a library's name as three long words.
///
/// # Safety
/// `base` is a library whose node is readable.
unsafe fn libs_name(base: u32) -> [u32; 3] {
    let mut name = [0u8; 12];
    // SAFETY: as the caller vouches; the name is NUL-terminated or cut.
    unsafe {
        let text = (*(base as *const t::Library)).lib_Node.ln_Name as *const u8;
        if !text.is_null() {
            for (index, byte) in name.iter_mut().enumerate() {
                *byte = *text.add(index);
                if *byte == 0 {
                    break;
                }
            }
        }
    }
    let long = |index: usize| u32::from_be_bytes([name[index], name[index + 1], name[index + 2], name[index + 3]]);
    [long(0), long(4), long(8)]
}

/// The history of one base, oldest first, with `at` placing addresses.
fn libs_history(base: u32, at: &dyn Fn(u32) -> String) -> String {
    // SAFETY: entries below the count are whole; one being written over
    // meanwhile is a line out of date, not a fault.
    let (count, events) = unsafe { (core::ptr::read_volatile(&raw const LIBS.nevents) as usize, &*(&raw const LIBS.events)) };
    let first = count.saturating_sub(EVENTS);
    let mut text = String::new();
    for index in first..count {
        let [what, task, event_base, caller, inside, count] = events[index % EVENTS];
        if event_base != base {
            continue;
        }
        let _ = writeln!(
            text,
            "memdiff: munge:   {} by task {task:08x} from {}{}{}, lib_OpenCnt {count} {}",
            if what & 3 == 1 { "open " } else { "close" },
            at(caller),
            if inside != 0 { format!(" in {}", at(inside)) } else { String::new() },
            if what & 4 != 0 { " (library code)" } else { "" },
            if what & 3 == 1 { "after" } else { "before" },
        );
    }
    text
}

/// The first program address in the 1 KB of stack above `at`, or 0.
///
/// # Safety
/// `at` is on a task's stack, with 1 KB readable above it.
unsafe fn program_caller(at: *const u8) -> u32 {
    // SAFETY: MUNGE's code bounds are set before counting is armed.
    let (start, end) = unsafe { ((*(&raw const MUNGE)).text_start, (*(&raw const MUNGE)).text_end) };
    for step in 0..512 {
        // SAFETY: within the 1 KB the caller vouches for.
        let value = unsafe { at.add(4 + step * 2).cast::<u32>().read_unaligned() };
        if (start..end).contains(&value) {
            return value;
        }
    }
    0
}

/// Whether `caller` is in a library's or device's own code: ROM, or within
/// 64K above one of their vectors' targets in RAM. What a library opens or
/// closes for itself, such as its expunge closing the libraries it opened
/// when ramlib loaded it, is not the program's. The program's own code is
/// never counted as a library's, even when it lies just above one.
///
/// # Safety
/// Called under Forbid, so the lists do not change.
unsafe fn library_code(caller: u32) -> bool {
    // SAFETY: MUNGE's code bounds are set before counting is armed.
    let (start, end) = unsafe { ((*(&raw const MUNGE)).text_start, (*(&raw const MUNGE)).text_end) };
    if (start..end).contains(&caller) {
        return false;
    }
    if (0x00e0_0000..0x0100_0000).contains(&caller) {
        return true;
    }
    let base = amiga_sys::exec_base() as *mut t::ExecBase;
    // SAFETY: under Forbid the lists do not change; each library's vectors
    // lie below its base, lib_NegSize bytes of six-byte entries.
    unsafe {
        for list in [&raw mut (*base).LibList, &raw mut (*base).DeviceList] {
            let mut node = (*list).lh_Head;
            while !(*node).ln_Succ.is_null() {
                let library = node as *const t::Library;
                for index in 1..=u32::from((*library).lib_NegSize) / 6 {
                    let entry = (library as u32) - index * 6;
                    if *(entry as *const u16) == 0x4ef9 {
                        let target = core::ptr::read_unaligned((entry + 2) as *const u32);
                        if target <= caller && caller - target < 0x1_0000 {
                            return true;
                        }
                    }
                }
                node = (*node).ln_Succ;
            }
        }
    }
    false
}

/// Counts an open of `base` by the running task. `place` is where the
/// caller's return address is on its stack.
unsafe extern "C" fn libs_opened(base: u32, place: *const u32) {
    let state = &raw mut LIBS;
    // SAFETY: under Forbid no other task changes the counts; the base was
    // just opened, so its node is readable.
    unsafe {
        if core::ptr::read_volatile(&raw const (*state).armed) == 0 || base == 0 {
            return;
        }
        let exec = amiga_sys::exec_base();
        amiga_sys::exec::Forbid(exec);
        let task = (*(exec as *mut t::ExecBase)).ThisTask as u32;
        let ours = !library_code(*place);
        let name = libs_name(base);
        let nnames = (*state).nnames as usize;
        match (&mut (*state).names)[..nnames].iter_mut().find(|entry| entry[0] == base) {
            Some(entry) => entry[1..].copy_from_slice(&name),
            None if nnames < LIB_HELD => {
                (*state).names[nnames] = [base, name[0], name[1], name[2]];
                (*state).nnames += 1;
            }
            None => {}
        }
        let count = u32::from((*(base as *const t::Library)).lib_OpenCnt);
        libs_event([if ours { 1 } else { 5 }, task, base, *place, program_caller(place.cast()), count]);
        if !ours {
            amiga_sys::exec::Permit(exec);
            return;
        }
        (*state).opens += 1;
        let helds = (*state).helds as usize;
        match (&mut (*state).held)[..helds].iter_mut().find(|entry| entry[0] == task && entry[1] == base) {
            Some(entry) => entry[2] = entry[2].wrapping_add(1),
            None if helds < LIB_HELD => {
                (*state).held[helds] = [task, base, 1];
                (*state).helds += 1;
            }
            None => {}
        }
        if !(&mut (*state).before)[..(*state).befores as usize].contains(&task) {
            let ntotals = (*state).ntotals as usize;
            match (&mut (*state).totals)[..ntotals].iter_mut().find(|entry| entry[0] == base) {
                Some(entry) => entry[1] = entry[1].wrapping_add(1),
                None if ntotals < LIB_HELD => {
                    (*state).totals[ntotals] = [base, 1];
                    (*state).ntotals += 1;
                }
                None => {}
            }
        }
        amiga_sys::exec::Permit(exec);
    }
}

/// Counts a close of `base` by the running task, before it is closed, and
/// reports one the task, or the program in all, has no open left for, and
/// any close of a base that is no longer listed. Nonzero for that last:
/// its close vector is gone, so the patch returns without calling it.
unsafe extern "C" fn libs_closing(base: u32, place: *const u32) -> u32 {
    let state = &raw mut LIBS;
    // SAFETY: under Forbid no other task changes the counts; a listed base
    // is open, so its node is readable; `place` is on the stack.
    unsafe {
        if core::ptr::read_volatile(&raw const (*state).armed) == 0 || base == 0 {
            return 0;
        }
        let exec = amiga_sys::exec_base();
        amiga_sys::exec::Forbid(exec);
        // A base no longer listed was expunged: its close vector is gone.
        let mut listed = false;
        for list in [&raw mut (*(exec as *mut t::ExecBase)).LibList, &raw mut (*(exec as *mut t::ExecBase)).DeviceList] {
            let mut node = (*list).lh_Head;
            while !(*node).ln_Succ.is_null() {
                listed |= node as u32 == base;
                node = (*node).ln_Succ;
            }
        }
        let task = (*(exec as *mut t::ExecBase)).ThisTask as u32;
        let ours = !library_code(*place);
        let inside = program_caller(place.cast());
        let count = if listed { u32::from((*(base as *const t::Library)).lib_OpenCnt) } else { u32::MAX };
        libs_event([if ours { 2 } else { 6 }, task, base, *place, inside, count]);
        if listed && !ours {
            amiga_sys::exec::Permit(exec);
            return 0;
        }
        let before = (&mut (*state).before)[..(*state).befores as usize].contains(&task);
        let mut kind = if listed { 0 } else { 3 };
        let mut total = 0;
        if ours {
            (*state).closes += 1;
            let helds = (*state).helds as usize;
            match (&mut (*state).held)[..helds].iter_mut().find(|entry| entry[0] == task && entry[1] == base) {
                Some(entry) if entry[2] != 0 => entry[2] -= 1,
                _ if !before && kind == 0 => kind = 1,
                _ => {}
            }
        }
        if ours && !before {
            let ntotals = (*state).ntotals as usize;
            match (&mut (*state).totals)[..ntotals].iter_mut().find(|entry| entry[0] == base) {
                Some(entry) => {
                    entry[1] = entry[1].wrapping_sub(1);
                    total = entry[1];
                }
                None if ntotals < LIB_HELD => {
                    (*state).totals[ntotals] = [base, u32::MAX];
                    (*state).ntotals += 1;
                    total = u32::MAX;
                }
                None => {}
            }
            if (total as i32) < 0 && kind != 3 {
                kind = 2;
            }
        }
        let reports = (*state).reports as usize;
        if (kind == 3 && reports < REPORTS) || (kind != 0 && reports < REPORTS / 2) {
            let name = if listed {
                libs_name(base)
            } else {
                let nnames = (*state).nnames as usize;
                (&(*state).names)[..nnames].iter().find(|entry| entry[0] == base).map_or([0; 3], |entry| [entry[1], entry[2], entry[3]])
            };
            (*state).report[reports] = [kind, task, base, *place, inside, if listed { count } else { 0 }, total, name[0], name[1], name[2]];
            core::ptr::write_volatile(&raw mut (*state).reports, reports as u32 + 1);
        }
        amiga_sys::exec::Permit(exec);
        u32::from(!listed)
    }
}

/// OpenLibrary's and OldOpenLibrary's patch: counts what the original opens.
macro_rules! libs_open_patch {
    ($name:ident, $index:expr) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                "movem.l %d1/%a0-%a1,-(%sp)",
                "lea {libs},%a0",
                "move.l ({old},%a0),%a0",
                "jsr (%a0)",
                "movem.l (%sp)+,%d1/%a0-%a1",
                "movem.l %d0-%d1/%a0-%a1,-(%sp)",
                "lea (16,%sp),%a0",                 "move.l %a0,-(%sp)",
                "move.l %d0,-(%sp)",
                "jsr {opened}",
                "addq.l #8,%sp",
                "movem.l (%sp)+,%d0-%d1/%a0-%a1",
                "rts",
                libs = sym LIBS,
                old = const core::mem::offset_of!(Libs, old) + $index * 4,
                opened = sym libs_opened,
            )
        }
    };
}
libs_open_patch!(libs_open_library, 0);
libs_open_patch!(libs_old_open_library, 1);

/// OpenDevice's patch: counts the device the original opens into the
/// request (A1), when it returns 0.
#[unsafe(naked)]
unsafe extern "C" fn libs_open_device() {
    core::arch::naked_asm!(
        "movem.l %d1/%a0-%a1,-(%sp)",
        "move.l %a2,-(%sp)",
        "lea {libs},%a2",
        "move.l ({old},%a2),%a2",
        "jsr (%a2)",
        "move.l (%sp)+,%a2",
        "movem.l (%sp)+,%d1/%a0-%a1",
        "tst.b %d0",
        "bne 1f",
        "movem.l %d0-%d1/%a0-%a1,-(%sp)",
        "lea (16,%sp),%a0",         "move.l %a0,-(%sp)",
        "move.l ({io_device},%a1),-(%sp)",
        "jsr {opened}",
        "addq.l #8,%sp",
        "movem.l (%sp)+,%d0-%d1/%a0-%a1",
        "1:",
        "rts",
        libs = sym LIBS,
        old = const core::mem::offset_of!(Libs, old) + 3 * 4,
        io_device = const core::mem::offset_of!(t::IORequest, io_Device),
        opened = sym libs_opened,
    )
}

/// CloseLibrary's patch: counts the close, then goes on to the original.
#[unsafe(naked)]
unsafe extern "C" fn libs_close_library() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d1/%a0-%a1,-(%sp)",
        "lea (20,%sp),%a0",         "move.l %a0,-(%sp)",
        "move.l %a1,-(%sp)",
        "jsr {closing}",
        "addq.l #8,%sp",
        "tst.l %d0",
        "bne 1f",
        "lea {libs},%a0",
        "move.l ({old},%a0),(16,%sp)",
        "movem.l (%sp)+,%d0-%d1/%a0-%a1",
        "rts",
        // An expunged base: its close is not called.
        "1:",
        "movem.l (%sp)+,%d0-%d1/%a0-%a1",
        "addq.l #4,%sp",
        "rts",
        libs = sym LIBS,
        old = const core::mem::offset_of!(Libs, old) + 2 * 4,
        closing = sym libs_closing,
    )
}

/// CloseDevice's patch: counts the close of the request's device (A1),
/// then goes on to the original.
#[unsafe(naked)]
unsafe extern "C" fn libs_close_device() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d1/%a0-%a1,-(%sp)",
        "lea (20,%sp),%a0",         "move.l %a0,-(%sp)",
        "move.l ({io_device},%a1),-(%sp)",
        "jsr {closing}",
        "addq.l #8,%sp",
        "tst.l %d0",
        "bne 1f",
        "lea {libs},%a0",
        "move.l ({old},%a0),(16,%sp)",
        "movem.l (%sp)+,%d0-%d1/%a0-%a1",
        "rts",
        // An expunged base: its close is not called.
        "1:",
        "movem.l (%sp)+,%d0-%d1/%a0-%a1",
        "addq.l #4,%sp",
        "rts",
        libs = sym LIBS,
        old = const core::mem::offset_of!(Libs, old) + 4 * 4,
        io_device = const core::mem::offset_of!(t::IORequest, io_Device),
        closing = sym libs_closing,
    )
}

/// Reports a signal to a task that is not running and not on exec's ready
/// or waiting list: one that has ended, whose structure exec would unlink
/// with stale links. In: A3 the task, D1 the mask or port, D2 the kind, A0
/// where the caller's return address is on the stack, A6 ExecBase. Changes
/// D0-D2, A0, A2, A3. Interrupt code signals too: the lists are walked and
/// the report written with interrupts off.
#[unsafe(naked)]
unsafe extern "C" fn libs_task_gone() {
    core::arch::naked_asm!(
        "move.l %a3,%d0",
        "cmp.l ({this_task},%a6),%d0",
        "beq 9f",
        "move.l %a4,-(%sp)",
        "lea {custom},%a4",
        "move.w #{off},({intena},%a4)",
        "add.b #1,({id_nest},%a6)",
        "move.l ({ready},%a6),%a2",
        "1:",
        "tst.l (%a2)",
        "beq 2f",
        "cmp.l %a2,%d0",
        "beq 7f",
        "move.l (%a2),%a2",
        "bra 1b",
        "2:",
        "move.l ({wait},%a6),%a2",
        "3:",
        "tst.l (%a2)",
        "beq 4f",
        "cmp.l %a2,%d0",
        "beq 7f",
        "move.l (%a2),%a2",
        "bra 3b",
        "4:",
        "jsr {report}",
        "7:",
        "sub.b #1,({id_nest},%a6)",
        "bge 8f",
        "move.w #{on},({intena},%a4)",
        "8:",
        "move.l (%sp)+,%a4",
        "9:",
        "rts",
        this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
        custom = const 0x00df_f000u32,
        off = const t::INTF_INTEN,
        on = const t::INTF_SETCLR | t::INTF_INTEN,
        intena = const core::mem::offset_of!(t::Custom, intena),
        id_nest = const core::mem::offset_of!(t::ExecBase, IDNestCnt),
        ready = const core::mem::offset_of!(t::ExecBase, TaskReady),
        wait = const core::mem::offset_of!(t::ExecBase, TaskWait),
        report = sym libs_signal_report,
    )
}

/// Writes a report to `Libs::signal`. In: A3 the task, D1 the mask, port
/// or Forbid count, D2 the kind, A0 where the caller's return address is
/// on the stack, A6 ExecBase, interrupts off. Changes D0, D1, A0, A2, A3.
#[unsafe(naked)]
unsafe extern "C" fn libs_signal_report() {
    core::arch::naked_asm!(
        "lea {libs},%a2",
        "move.l ({signals},%a2),%d0",
        "addq.l #1,%d0",
        "move.l %d0,({signals},%a2)",
        "subq.l #1,%d0",
        "cmpi.l #{report_max},%d0",
        "bcc 9f",
        "lsl.l #6,%d0",
        "lea ({signal},%a2),%a2",
        "adda.l %d0,%a2",
        "move.l %a3,(%a2)",
        "move.l %d1,(4,%a2)",
        "move.l ({this_task},%a6),(8,%a2)",
        "move.l (%a0),(12,%a2)",
        "move.l %d2,(20,%a2)",
        "move.l ({ln_name},%a3),(28,%a2)",
        "move.l ({this_task},%a6),%a3",
        "move.l ({ln_name},%a3),(24,%a2)",
        // The running task's name, its first 12 bytes.
        "moveq #0,%d1",
        "move.l %d1,(32,%a2)",
        "move.l %d1,(36,%a2)",
        "move.l %d1,(40,%a2)",
        "move.l (24,%a2),%d1",
        "beq 5f",
        "move.l %a0,-(%sp)",
        "move.l %d1,%a0",
        "lea (32,%a2),%a3",
        "moveq #12,%d0",
        "1:",
        "move.b (%a0)+,%d1",
        "beq 2f",
        "move.b %d1,(%a3)+",
        "subq.l #1,%d0",
        "bne 1b",
        "2:",
        "move.l (%sp)+,%a0",
        "5:",
        // The first program address on the stack from the caller's on.
        "moveq #0,%d1",
        "move.l %d1,(16,%a2)",
        "lea {munge},%a3",
        "move.l #512,%d0",
        "6:",
        "move.l (%a0),%d1",
        "lea (2,%a0),%a0",
        "cmp.l ({text_start},%a3),%d1",
        "bcs 3f",
        "cmp.l ({text_end},%a3),%d1",
        "bcc 3f",
        "move.l %d1,(16,%a2)",
        "bra 9f",
        "3:",
        "subq.l #1,%d0",
        "bne 6b",
        "9:",
        "rts",
        this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
        libs = sym LIBS,
        munge = sym MUNGE,
        signals = const core::mem::offset_of!(Libs, signals),
        signal = const core::mem::offset_of!(Libs, signal),
        report_max = const REPORTS,
        ln_name = const core::mem::offset_of!(t::Node, ln_Name),
        text_start = const core::mem::offset_of!(Munge, text_start),
        text_end = const core::mem::offset_of!(Munge, text_end),
    )
}

/// Permit's patch: a Permit with task switching not forbidden would leave
/// TDNestCnt below -1, after which the task's next Forbid forbids nothing.
/// It is reported and not passed on.
#[unsafe(naked)]
unsafe extern "C" fn libs_permit() {
    core::arch::naked_asm!(
        "tst.b ({td_nest},%a6)",
        "bmi 1f",
        "subq.l #4,%sp",
        "move.l %a0,-(%sp)",
        "lea {libs},%a0",
        "move.l ({old},%a0),(4,%sp)",
        "move.l (%sp)+,%a0",
        "rts",
        "1:",
        "movem.l %d0-%d2/%a0-%a4,-(%sp)",
        "lea {libs},%a2",
        "tst.l ({armed},%a2)",
        "beq 2f",
        "lea {custom},%a4",
        "move.w #{off},({intena},%a4)",
        "add.b #1,({id_nest},%a6)",
        "move.l ({this_task},%a6),%a3",
        "move.b ({td_nest},%a6),%d1",
        "ext.w %d1",
        "ext.l %d1",
        "moveq #3,%d2",
        "lea (32,%sp),%a0",
        "jsr {report}",
        "sub.b #1,({id_nest},%a6)",
        "bge 2f",
        "move.w #{on},({intena},%a4)",
        "2:",
        "movem.l (%sp)+,%d0-%d2/%a0-%a4",
        "rts",
        td_nest = const core::mem::offset_of!(t::ExecBase, TDNestCnt),
        id_nest = const core::mem::offset_of!(t::ExecBase, IDNestCnt),
        this_task = const core::mem::offset_of!(t::ExecBase, ThisTask),
        custom = const 0x00df_f000u32,
        off = const t::INTF_INTEN,
        on = const t::INTF_SETCLR | t::INTF_INTEN,
        intena = const core::mem::offset_of!(t::Custom, intena),
        libs = sym LIBS,
        armed = const core::mem::offset_of!(Libs, armed),
        old = const core::mem::offset_of!(Libs, old) + 6 * 4,
        report = sym libs_signal_report,
    )
}

/// Signal's patch: A1 the task, D0 the signals.
#[unsafe(naked)]
unsafe extern "C" fn libs_signal() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d2/%a0-%a3,-(%sp)",
        "lea {libs},%a2",
        "move.l ({old},%a2),(28,%sp)",
        "tst.l ({armed},%a2)",
        "beq 1f",
        "move.l %a1,%d1",
        "beq 1f",
        "move.l %d1,%a3",
        "move.l %d0,%d1",
        "moveq #1,%d2",
        "lea (32,%sp),%a0",
        "jsr {gone}",
        "1:",
        "movem.l (%sp)+,%d0-%d2/%a0-%a3",
        "rts",
        libs = sym LIBS,
        gone = sym libs_task_gone,
        old = const core::mem::offset_of!(Libs, old) + 5 * 4,
        armed = const core::mem::offset_of!(Libs, armed),
    )
}

/// What PutMsg or ReplyMsg sends to the port in A3 signals its task, when
/// the port is not in a freed block (`munge_sent` reports those) and signals.
/// In: A0 where the return address is on the stack, A6 ExecBase. Changes
/// D0-D2, A0, A2, A3.
#[unsafe(naked)]
unsafe extern "C" fn libs_port_task() {
    core::arch::naked_asm!(
        "cmpi.l #{freed},(%a3)",
        "beq 9f",
        // PA_SIGNAL: the two action bits clear.
        "move.b ({flags},%a3),%d0",
        "lsl.b #6,%d0",
        "bne 9f",
        "move.l %a3,%d1",
        "move.l ({sig_task},%a3),%d0",
        "beq 9f",
        "move.l %d0,%a3",
        "moveq #2,%d2",
        "jsr {gone}",
        "9:",
        "rts",
        freed = const FREED,
        flags = const core::mem::offset_of!(t::MsgPort, mp_Flags),
        sig_task = const core::mem::offset_of!(t::MsgPort, mp_SigTask),
        gone = sym libs_task_gone,
    )
}

/// One report of a signal to an ended task.
fn signal_line(entry: &[u32; 16], at: &dyn Fn(u32) -> String) -> String {
    let [task, detail, running, caller, inside, kind, _, task_name, ..] = *entry;
    let bytes: Vec<u8> = entry[8..11].iter().flat_map(|long| long.to_be_bytes()).take_while(|&byte| byte != 0).collect();
    format!(
        "{} task {task:08x} (name at {task_name:08x}) that is not running, ready or waiting, by task {running:08x} {:?} from {}{}",
        match kind {
            1 => format!("signal {detail:#010x} to"),
            2 => format!("message to port {detail:08x} of"),
            _ => return format!(
                "Permit with task switching not forbidden (TDNestCnt {}), not passed on, by task {running:08x} {:?} from {}{}",
                detail as i32,
                String::from_utf8_lossy(&bytes),
                at(caller),
                if inside != 0 { format!(" in {}", at(inside)) } else { String::new() }
            ),
        },
        String::from_utf8_lossy(&bytes),
        at(caller),
        if inside != 0 { format!(" in {}", at(inside)) } else { String::new() }
    )
}

/// The library balance patches and their LVOs, in `Libs::old`'s order.
const LIB_OFFSETS: [i32; 7] = [-552, -408, -414, -444, -450, -324, -138];

/// One library balance report, with `at` placing addresses.
fn libs_line(entry: &[u32; 10], at: &dyn Fn(u32) -> String) -> String {
    let [kind, task, base, caller, inside, count, total, ..] = *entry;
    let bytes: Vec<u8> = entry[7..].iter().flat_map(|long| long.to_be_bytes()).take_while(|&byte| byte != 0).collect();
    format!(
        "{} {base:08x} {:?} (lib_OpenCnt {count}, program opens less closes {}) by task {task:08x} from {}{}",
        match kind {
            1 => "closed with no open of its own by the task:",
            2 => "closed more often than the program opened it:",
            _ => "closed after it was expunged:",
        },
        String::from_utf8_lossy(&bytes),
        total as i32,
        at(caller),
        if inside != 0 { format!(" in {}", at(inside)) } else { String::new() }
    )
}

/// The library function `address` is in, as "name LVO -N +offset": the
/// vector whose `jmp` goes to the nearest entry at or below it, within 16K.
fn routine(address: u32) -> Option<String> {
    let base = amiga_sys::exec_base() as *mut t::ExecBase;
    let mut best: Option<(u32, u32, [u8; 32])> = None;
    // SAFETY: under Forbid the library list does not change; each library's
    // vectors lie below its base, lib_NegSize bytes of six-byte entries.
    unsafe {
        amiga_sys::exec::Forbid(base);
        let mut node = (*base).LibList.lh_Head;
        while !(*node).ln_Succ.is_null() {
            let library = node as *const t::Library;
            let entries = u32::from((*library).lib_NegSize) / 6;
            for index in 1..=entries {
                let entry = (library as u32) - index * 6;
                if *(entry as *const u16) != 0x4ef9 {
                    continue;
                }
                let target = core::ptr::read_unaligned((entry + 2) as *const u32);
                if target <= address && address - target < 0x4000 && best.is_none_or(|(_, start, _)| target > start) {
                    let mut name = [0u8; 32];
                    let text = (*node).ln_Name as *const u8;
                    if !text.is_null() {
                        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                        name[..bytes.len().min(31)].copy_from_slice(&bytes[..bytes.len().min(31)]);
                    }
                    best = Some((index * 6, target, name));
                }
            }
            node = (*node).ln_Succ;
        }
        amiga_sys::exec::Permit(base);
    }
    let (lvo, start, name) = best?;
    let name = String::from_utf8_lossy(&name[..name.iter().position(|&byte| byte == 0).unwrap_or(32)]).into_owned();
    Some(format!("{name} LVO -{lvo} +{:#x}", address - start))
}

/// The freeing task's name in a munge report, as much as was kept.
fn munge_name(entry: &[u32; 12]) -> String {
    let bytes: Vec<u8> = entry[8..].iter().flat_map(|long| long.to_be_bytes()).take_while(|&byte| byte != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A munge report of a block freed with a public port or semaphore, a
/// library or a device listed in it, or with such a node's name in it.
fn listed_line(entry: &[u32; 8], at: &dyn Fn(u32) -> String) -> String {
    let [block, size, node, list, task, caller, name, _] = *entry;
    let kind = ["port", "semaphore", "library", "device"].get(list as usize).copied().unwrap_or("node");
    let what = if node.wrapping_sub(block) < size { "" } else { "the name of " };
    // SAFETY: the block was kept, so a name inside it is as it was; one
    // elsewhere may have gone, and is read for 31 bytes at most.
    let name = if name == 0 {
        String::new()
    } else {
        let bytes = unsafe { core::slice::from_raw_parts(name as *const u8, 31) };
        String::from_utf8_lossy(&bytes[..bytes.iter().position(|&byte| byte == 0).unwrap_or(31)]).into_owned()
    };
    format!(
        "block {block:08x} of {size} bytes freed by task {task:08x} from {} with {what}{kind} {node:08x} {name:?} still listed",
        at(caller),
    )
}

/// The sending task's name in a munge report of a message sent to a freed
/// port, as much as was kept.
fn sent_name(entry: &[u32; 8]) -> String {
    let bytes: Vec<u8> = entry[5..].iter().flat_map(|long| long.to_be_bytes()).take_while(|&byte| byte != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// AvailMem's patch: frees every held block, checking each, so that what a
/// program counts as free is what it would be without the patches.
#[unsafe(naked)]
unsafe extern "C" fn munge_avail_mem() {
    core::arch::naked_asm!(
        "subq.l #4,%sp",
        "movem.l %d0-%d4/%a0-%a3,-(%sp)",
        "lea {munge},%a2",
        "tst.l ({armed},%a2)",
        "beq 3f",
        "add.b #1,({nest},%a6)",
        "1:",
        "tst.l ({count},%a2)",
        "beq 2f",
        "jsr {evict}",
        "bra 1b",
        "2:",
        "jsr (-138,%a6)",
        "3:",
        "move.l ({old_avail},%a2),(36,%sp)",
        "movem.l (%sp)+,%d0-%d4/%a0-%a3",
        "rts",
        munge = sym MUNGE,
        evict = sym munge_evict,
        armed = const core::mem::offset_of!(Munge, armed),
        count = const core::mem::offset_of!(Munge, count),
        old_avail = const core::mem::offset_of!(Munge, old_avail),
        nest = const core::mem::offset_of!(t::ExecBase, TDNestCnt),
    )
}

/// `memdiff munge [--yield] PROGRAM ARGS`: runs PROGRAM on this process with every
/// freed block filled with `FREED` and held back from reuse for a while, and
/// every new block not asked to be cleared filled with `FRESH`, system-wide,
/// as MungWall does. A library base, vector or function pointer read from
/// freed memory is then odd and faults where it is used; a write to freed
/// memory is found when the block is freed for real, and reported with who
/// freed it. AvailMem frees every held block first, so free memory counts
/// as it would without the patches.
fn munge(program: &str, words: &[&str]) {
    let (yields, program, words) = match (program, words) {
        ("--yield", [program, words @ ..]) => (1, *program, words),
        ("--yield", []) => {
            println!("usage: memdiff munge [--yield] PROGRAM ARGS");
            return;
        }
        _ => (0, program, words),
    };
    let exec = Exec::open(37).expect("exec");
    let dos = Dos::open(37).expect("dos");
    let state = &raw mut MUNGE;
    let program = std::ffi::CString::new(program).expect("program");
    let line = format!("{}\n", shell_line(words));
    // SAFETY: the file is a program, run once from this load.
    let segments = match unsafe { dos.LoadSeg(&program) } {
        Ok(segments) => segments,
        Err(_) => {
            println!("memdiff: cannot load {}", program.to_string_lossy());
            return;
        }
    };
    let base = exec.as_raw() as *mut t::ExecBase;
    let patches = [munge_alloc_mem as *const core::ffi::c_void, munge_free_mem as _, munge_avail_mem as _, munge_put_msg as _, munge_reply_msg as _];
    const OFFSETS: [i32; 5] = [-198, -210, -216, -366, -378];
    let lib_patches = [libs_open_library as *const core::ffi::c_void, libs_old_open_library as _, libs_close_library as _, libs_open_device as _, libs_close_device as _, libs_signal as _, libs_permit as _];
    let forbidden = exec.Forbid();
    // SAFETY: under Forbid no other task runs between a patch going in and
    // its original being stored; nothing is munged until `armed` is set.
    unsafe {
        let code = (segments.as_raw().0 as u32) << 2;
        (*state).text_start = code + 4;
        (*state).text_end = code - 4 + *((code - 4) as *const u32);
        for (index, (&offset, &patch)) in OFFSETS.iter().zip(&patches).enumerate() {
            let old = amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, patch) as u32;
            match index {
                0 => (*state).old_alloc = old,
                1 => (*state).old_free = old,
                2 => (*state).old_avail = old,
                3 => (*state).old_put = old,
                _ => (*state).old_reply = old,
            }
        }
        (*state).yields = yields;
        core::ptr::write_volatile(&raw mut (*state).armed, 1);
        let libs = &raw mut LIBS;
        for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
            let mut node = (*list).lh_Head;
            while !(*node).ln_Succ.is_null() && ((*libs).befores as usize) < (*libs).before.len() {
                (*libs).before[(*libs).befores as usize] = node as u32;
                (*libs).befores += 1;
                node = (*node).ln_Succ;
            }
        }
        for (index, (&offset, &patch)) in LIB_OFFSETS.iter().zip(&lib_patches).enumerate() {
            (*libs).old[index] = amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, patch) as u32;
        }
        core::ptr::write_volatile(&raw mut (*libs).armed, 1);
    }
    exec.Permit(forbidden);
    // Whether AllocVec and FreeVec go through the patched functions.
    // SAFETY: a block freed as it was made; the counters are read while this
    // task is the only one that could call, which is near enough for a yes.
    let (vec_alloc, vec_free) = unsafe {
        let (allocs, frees) = (core::ptr::read_volatile(&raw const (*state).allocs), core::ptr::read_volatile(&raw const (*state).frees));
        let block = amiga_sys::exec::AllocVec(exec.as_raw(), 16, t::MEMF_ANY);
        let vec_alloc = core::ptr::read_volatile(&raw const (*state).allocs) != allocs;
        amiga_sys::exec::FreeVec(exec.as_raw(), block);
        (vec_alloc, core::ptr::read_volatile(&raw const (*state).frees) != frees)
    };
    println!("memdiff: munge: AllocVec through AllocMem {vec_alloc}, FreeVec through FreeMem {vec_free}");
    let at = |address: u32| match place(segments.as_raw(), address) {
        Some((hunk, offset)) => format!("hunk {hunk} +{offset:#x}"),
        None => match routine(address) {
            Some(routine) => format!("{address:08x} ({routine})"),
            None => format!("{address:08x}"),
        },
    };
    let describe = |entry: &[u32; 12]| {
        let [block, size, offset, value, changed, task, caller, inside, ..] = *entry;
        format!(
            "memdiff: munge: block {block:08x} of {size} bytes freed by task {task:08x} {:?} from {}{}: {changed} long words written after, the first at +{offset} ({value:08x})\n",
            munge_name(entry),
            at(caller),
            if inside != 0 { format!(" in {}", at(inside)) } else { String::new() }
        )
    };
    // A program that hangs never returns to print what was found: each new
    // report goes to MUNGE_REPORTS (default SYS:munge.txt) as it is found.
    let reports_path = std::env::var("MUNGE_REPORTS").unwrap_or_else(|_| "SYS:munge.txt".into());
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watcher = {
        let (done, at_text) = (done.clone(), (segments.as_raw().0 as u32) << 2);
        let path = reports_path.clone();
        std::thread::spawn(move || {
            let state = &raw mut MUNGE;
            let dos = Dos::open(37).expect("dos");
            let mut written = 0;
            let mut text = String::new();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                dos.Delay(25);
                // SAFETY: a long word read; the reports below it are written
                // before it counts them, under Forbid.
                let (reports, report, sends, sent, lists, listed, closes, closed, signals, signal) = unsafe {
                    amiga_sys::exec::Disable(amiga_sys::exec_base());
                    let copy = (
                        core::ptr::read_volatile(&raw const (*state).reports),
                        (*state).report,
                        core::ptr::read_volatile(&raw const (*state).sends),
                        (*state).sent,
                        core::ptr::read_volatile(&raw const (*state).lists),
                        (*state).listed,
                        core::ptr::read_volatile(&raw const LIBS.reports),
                        (*(&raw const LIBS)).report,
                        core::ptr::read_volatile(&raw const LIBS.signals),
                        (*(&raw const LIBS)).signal,
                    );
                    amiga_sys::exec::Enable(amiga_sys::exec_base());
                    copy
                };
                if reports + sends + lists + closes + signals != written {
                    text.clear();
                    for entry in signal.iter().take((signals as usize).min(REPORTS)) {
                        let _ = writeln!(text, "munge: {} (code at {at_text:08x})", signal_line(entry, &|address| format!("{address:08x}")));
                    }
                    for entry in closed.iter().take((closes as usize).min(REPORTS)) {
                        let _ = writeln!(text, "munge: {} (code at {at_text:08x})", libs_line(entry, &|address| format!("{address:08x}")));
                        if entry[0] == 3 {
                            text.push_str(&libs_history(entry[2], &|address| format!("{address:08x}")));
                        }
                    }
                    for entry in listed.iter().take((lists as usize).min(REPORTS)) {
                        let _ = writeln!(text, "{}", listed_line(entry, &|address| format!("{address:08x}")));
                    }
                    for entry in sent.iter().take((sends as usize).min(REPORTS)) {
                        let [port, message, task, caller, inside, ..] = *entry;
                        let _ = writeln!(text, "munge: message {message:08x} sent by task {task:08x} {:?} from {caller:08x} program {inside:08x} (code at {at_text:08x}) to a freed port {port:08x}", sent_name(entry));
                    }
                    for entry in report.iter().take((reports as usize).min(REPORTS)) {
                        let [block, size, offset, value, changed, task, caller, inside, ..] = *entry;
                        let _ = writeln!(text, "munge: block {block:08x} of {size} bytes freed by task {task:08x} {:?} from {caller:08x} program {inside:08x} (code at {at_text:08x}): {changed} long words written after, the first at +{offset} ({value:08x})", munge_name(entry));
                    }
                    let _ = std::fs::write(&path, &text);
                    written = reports + sends + lists + closes + signals;
                }
            }
        })
    };
    // While it runs, the Shell's command is the program, as when the Shell
    // runs it itself: `memdiff hang` then places its code by name and hunk.
    let mut name = [0u8; 256];
    let name = dos.GetProgramName(&mut name).map(|name| name.to_owned()).ok();
    let leaf = program.to_bytes().rsplit(|&byte| byte == b'/' || byte == b':').next().unwrap_or_default();
    dos.SetProgramName(&std::ffi::CString::new(leaf).expect("leaf"));
    // SAFETY: this process's own CLI structure, if it has one; the module is
    // put back before the segments are unloaded.
    let cli = unsafe { (((*((*base).ThisTask as *const t::Process)).pr_CLI.0 as u32) << 2) as *mut t::CommandLineInterface };
    let module = (!cli.is_null()).then(|| unsafe { core::mem::replace(&mut (*cli).cli_Module, segments.as_raw()) });
    // SAFETY: the segments are a program that returns to RunCommand; the
    // line ends with a newline, as RunCommand wants.
    let code = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as i32) };
    if let Some(module) = module {
        // SAFETY: as above.
        unsafe { (*cli).cli_Module = module };
    }
    if let Some(name) = name {
        dos.SetProgramName(&name);
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = watcher.join();
    // Every held block checked and freed, then the patches stop munging.
    let forbidden = exec.Forbid();
    // SAFETY: AvailMem's patch checks and frees every held block; under
    // Forbid no other task frees meanwhile, and `armed` is cleared before
    // Permit.
    let (allocs, frees, held, reports, report, sends, sent, lists, listed) = unsafe {
        amiga_sys::exec::AvailMem(exec.as_raw(), t::MEMF_ANY);
        core::ptr::write_volatile(&raw mut (*state).armed, 0);
        core::ptr::write_volatile(&raw mut LIBS.armed, 0);
        ((*state).allocs, (*state).frees, (*state).held_total, (*state).reports, (*state).report, (*state).sends, (*state).sent, (*state).lists, (*state).listed)
    };
    // SAFETY: counting is disarmed; nothing changes these any more.
    let (opens, closes, closed, signals, signal) = unsafe { (LIBS.opens, LIBS.closes, (*(&raw const LIBS)).report, LIBS.signals, (*(&raw const LIBS)).signal) };
    let close_reports = closed.iter().take((unsafe { LIBS.reports } as usize).min(REPORTS)).count();
    let expunged = closed.iter().take(close_reports).filter(|entry| entry[0] == 3).count();
    exec.Permit(forbidden);
    println!("memdiff: munge: code {code}: {allocs} allocations, {frees} frees, {held} munged, {reports} written after free, {sends} sent to a freed port, {lists} freed while listed");
    println!("memdiff: munge: {opens} library and device opens, {closes} closes outside library code, {} unbalanced, {expunged} after expunge", close_reports - expunged);
    for entry in closed.iter().take(close_reports) {
        println!("memdiff: munge: {}", libs_line(entry, &at));
        if entry[0] == 3 {
            print!("{}", libs_history(entry[2], &at));
        }
    }
    println!("memdiff: munge: {signals} signals to a task that had ended or Permits without Forbid");
    for entry in signal.iter().take((signals as usize).min(REPORTS)) {
        println!("memdiff: munge: {}", signal_line(entry, &at));
    }
    for entry in listed.iter().take((lists as usize).min(REPORTS)) {
        println!("memdiff: munge: {}", listed_line(entry, &at));
    }
    for entry in report.iter().take((reports as usize).min(REPORTS)) {
        print!("{}", describe(entry));
    }
    for entry in sent.iter().take((sends as usize).min(REPORTS)) {
        let [port, message, task, caller, inside, ..] = *entry;
        println!(
            "memdiff: munge: message {message:08x} sent by task {task:08x} {:?} from {}{} to a freed port {port:08x}",
            sent_name(entry),
            at(caller),
            if inside != 0 { format!(" in {}", at(inside)) } else { String::new() }
        );
    }
    let forbidden = exec.Forbid();
    // SAFETY: under Forbid; each vector is put back only if it is still the
    // patch, since something patched over it would otherwise be cut off.
    let kept = unsafe {
        let mut kept = false;
        for (index, (&offset, &patch)) in OFFSETS.iter().zip(&patches).enumerate() {
            let old = match index {
                0 => (*state).old_alloc,
                1 => (*state).old_free,
                2 => (*state).old_avail,
                3 => (*state).old_put,
                _ => (*state).old_reply,
            };
            let current = amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, old as *const _);
            if current as *const core::ffi::c_void != patch {
                amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, current);
                kept = true;
            }
        }
        for (index, (&offset, &patch)) in LIB_OFFSETS.iter().zip(&lib_patches).enumerate() {
            let old = LIBS.old[index];
            let current = amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, old as *const _);
            if current as *const core::ffi::c_void != patch {
                amiga_sys::exec::SetFunction(exec.as_raw(), base.cast(), offset, current);
                kept = true;
            }
        }
        kept
    };
    exec.Permit(forbidden);
    drop(segments);
    if kept {
        // The patches stay in use, so their code must stay loaded.
        println!("memdiff: another program patched the same functions; waiting for ever");
        exec.Wait(0);
    }
    // An unbalanced close is a lead, not proof: a library's code the
    // filter misses counts as the program's. An expunged close is proof.
    if reports + sends + lists + signals != 0 || expunged != 0 {
        std::process::exit(20);
    }
}

/// How `hang` wakes between its looks: after a DOS Delay of so many ticks,
/// or after so many vertical blanks, counted by an interrupt server.
enum Wakeup {
    Delay(u32),
    /// So many frames, the Shell number whose process must stand still
    /// that long, or 0 to look every time, and the looks in a row after
    /// which a file is written to SYS:, or 0 for none.
    Frames(u32, u32, u32),
}

/// The frame server's data: the frames counted, the count that wakes,
/// the task to signal, its signal mask, the task watched or 0, the times
/// the watched task had been given the CPU at the last frame, and the times
/// it has been given the CPU, which its launch hook counts.
static mut FRAMES: [u32; 7] = [0; 7];

/// The watched task's launch hook: counts in `FRAMES[6]`. Exec's dispatcher
/// calls it, so every register is kept.
#[unsafe(naked)]
unsafe extern "C" fn watch_launch() {
    core::arch::naked_asm!(
        "move.l %a0,-(%sp)",
        "move.l %d0,-(%sp)",
        "lea {frames},%a0",
        "move.l (24,%a0),%d0",
        "addq.l #1,%d0",
        "move.l %d0,(24,%a0)",
        "move.l (%sp)+,%d0",
        "move.l (%sp)+,%a0",
        "rts",
        frames = sym FRAMES,
    );
}

/// The vertical-blank server of `hang`'s frame mode: counts in `FRAMES[0]`,
/// and at `FRAMES[1]` starts again and signals task `FRAMES[2]` with mask
/// `FRAMES[3]`. With a task in `FRAMES[4]`, a frame counts only while that
/// task waits and has not been given the CPU since the last frame;
/// otherwise the count starts again. Called with A1 the server's data; ends
/// with Z set, so that the servers after it run.
#[unsafe(naked)]
unsafe extern "C" fn hang_frame() {
    core::arch::naked_asm!(
        "move.l (16,%a1),%d0",
        "beq 2f",
        "move.l %d0,%a0",
        // tc_State: TS_WAIT is 4.
        "move.b (15,%a0),%d1",
        "cmpi.b #4,%d1",
        "bne 3f",
        "move.l (24,%a1),%d0",
        "cmp.l (20,%a1),%d0",
        "beq 2f",
        "move.l %d0,(20,%a1)",
        "3:",
        "move.l #0,(%a1)",
        "bra 1f",
        "2:",
        "move.l (%a1),%d0",
        "addq.l #1,%d0",
        "move.l %d0,(%a1)",
        "cmp.l (4,%a1),%d0",
        "bcs 1f",
        "move.l #0,(%a1)",
        "move.l (12,%a1),%d0",
        "move.l (8,%a1),%a1",
        "move.l 4,%a6",
        "jsr (-324,%a6)",
        "1:",
        "moveq #0,%d0",
        "rts",
    );
}

/// Lists the requests on timer.device's own lists. Its base is private, so
/// they are found by shape: a list head (first node, NULL, last node) in
/// the base past its Library node, whose first node points back at it.
/// Each request is shown as node: command, the time in it (the device may
/// keep the time it ends there), and the task its reply port signals.
fn timer_lists(out: &mut String) {
    const LISTS: usize = 8;
    const NODES: usize = 16;
    // Per list: offset, count, then per node: node, command, secs, micros, task.
    let mut found = [(0u32, 0usize, [[0u32; 5]; NODES]); LISTS];
    let mut lists = 0;
    let mut names = [[0u8; 16]; LISTS * NODES];
    let exec = amiga_sys::exec_base();
    // SAFETY: under Disable neither the device list nor timer.device's lists
    // change; every address read lies in the base or in a node whose links
    // were checked to lead back to the list. Nothing here allocates.
    let base = unsafe {
        amiga_sys::exec::Disable(exec);
        let device = amiga_sys::exec::FindName(exec, &raw mut (*exec).DeviceList, c"timer.device".as_ptr().cast()) as u32;
        if device != 0 {
            let size = u32::from((*(device as *const t::Library)).lib_PosSize);
            let mut offset = size_of::<t::Library>() as u32;
            while offset + 12 <= size && lists < LISTS {
                let head = device + offset;
                let (first, tail, last) = (*(head as *const u32), *((head + 4) as *const u32), *((head + 8) as *const u32));
                let empty = first == head + 4 && last == head;
                let linked = first & 1 == 0 && first > 0x400 && *((first + 4) as *const u32) == head;
                if tail == 0 && !empty && linked {
                    let (mut node, mut count) = (first, 0);
                    while count < NODES && node & 1 == 0 && node > 0x400 && *(node as *const u32) != 0 {
                        let port = *((node + 14) as *const u32);
                        let task = if port > 0x400 && port & 1 == 0 { *((port + 16) as *const u32) } else { 0 };
                        found[lists].2[count] = [node, u32::from(*((node + 28) as *const u16)), *((node + 32) as *const u32), *((node + 36) as *const u32), task];
                        let name = if task > 0x400 && task & 1 == 0 { *((task + 10) as *const u32) } else { 0 };
                        if name > 0x400 {
                            let bytes = CStr::from_ptr(name as *const _).to_bytes();
                            names[lists * NODES + count][..bytes.len().min(15)].copy_from_slice(&bytes[..bytes.len().min(15)]);
                        }
                        count += 1;
                        node = *(node as *const u32);
                    }
                    found[lists].0 = offset;
                    found[lists].1 = count;
                    lists += 1;
                    offset += 12;
                } else {
                    offset += 2;
                }
            }
        }
        amiga_sys::exec::Enable(exec);
        device
    };
    let _ = writeln!(out, "timer.device {base:08x}: {lists} lists with requests");
    for (list, (offset, count, nodes)) in found[..lists].iter().enumerate() {
        let _ = write!(out, "  +{offset}:");
        for (index, node) in nodes[..*count].iter().enumerate() {
            let name = &names[list * NODES + index];
            let _ = write!(out, " {:08x} cmd {} {}.{:06} task {:08x} {:?};", node[0], node[1], node[2], node[3], node[4], String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(16)]));
        }
        out.push('\n');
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
    /// The node, its links, and the list it was found on: R ready, W waiting.
    node: u32,
    succ: u32,
    pred: u32,
    list: u8,
    /// A process's messages queued on its pr_MsgPort, and the first few as
    /// message and DOS packet type.
    queued: u32,
    messages: [(u32, u32); 3],
    /// DOS packets on its stack: message, ln_Pred, ln_Type, type, port,
    /// Res1, Res2, Arg1.
    packet: [[u32; 8]; 2],
    packets: usize,
}

/// A semaphore as `hang` saw it: name, address, nest and queue counts,
/// owner, and the first of its waiters (a shared waiter may be marked in bit 0).
struct Held {
    name: [u8; 32],
    at: u32,
    nest: i16,
    queue: i16,
    owner: u32,
    waiters: [u32; 4],
    waiting: usize,
}

/// The process of Shell number `cli`, or 0.
fn cli_process(cli: u32) -> u32 {
    let base = amiga_sys::exec_base();
    // SAFETY: under Forbid no task starts, ends or changes lists.
    unsafe {
        amiga_sys::exec::Forbid(base);
        let mut found = 0;
        for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
            let mut node = (*list).lh_Head as *const t::Node;
            while !(*node).ln_Succ.is_null() {
                let process = node as *const t::Process;
                if (*node).ln_Type == t::NT_PROCESS as u8 && (*process).pr_CLI.0 != 0 && (*process).pr_TaskNum as u32 == cli {
                    found = node as u32;
                }
                node = (*node).ln_Succ;
            }
        }
        amiga_sys::exec::Permit(base);
        found
    }
}

/// `memdiff hang TICKS FILE`: every TICKS ticks, writes FILE.0 or FILE.1
/// in turn, afresh, with
/// each task's state, the signals it waits for and has, its Forbid and
/// Disable counts, and the code addresses on its stack, newest first: as
/// command, hunk and offset in a Shell command's code, or the address in
/// ROM. Start it with `Run` before a program that may hang; what the newer
/// file holds when the program stops is where each task waits. Nothing is written while
/// task switching stays forbidden: that, too, says where it hangs.
///
/// With [`Wakeup::Frames`] it is woken by a vertical-blank interrupt server
/// instead, so that it keeps no timer request pending, and it also lists the
/// requests on timer.device's own lists.
fn hang(wakeup: Wakeup, path: &str) {
    const ROM: core::ops::Range<u32> = 0x00f8_0000..0x0100_0000;
    let dos = Dos::open(37).expect("dos");
    let exec = Exec::open(37).expect("exec");
    let frames = match &wakeup {
        Wakeup::Delay(_) => None,
        Wakeup::Frames(count, cli, _) => {
            let watched = if *cli == 0 { 0 } else { cli_process(*cli) };
            if *cli != 0 && watched == 0 {
                eprintln!("memdiff: vhang: no Shell {cli}");
                return;
            }
            let signal = exec.AllocSignal(-1).expect("signal");
            // SAFETY: an Interrupt of zeros is valid; the node is filled in
            // before the server is added, and the server stays for the life
            // of this process, which waits here for ever.
            let interrupt: &'static mut t::Interrupt = Box::leak(Box::new(unsafe { core::mem::zeroed() }));
            interrupt.is_Node.ln_Type = t::NT_INTERRUPT as u8;
            interrupt.is_Node.ln_Name = c"memdiff hang".as_ptr() as *mut _;
            interrupt.is_Data = (&raw mut FRAMES).cast();
            interrupt.is_Code = Some(hang_frame);
            // SAFETY: FRAMES is set before the server that reads it is added.
            unsafe {
                FRAMES = [0, *count, (*amiga_sys::exec_base()).ThisTask as u32, signal.mask(), watched, 0, 0];
                if watched != 0 {
                    // The hook stays for good: this process never ends.
                    let task = watched as *mut t::Task;
                    amiga_sys::exec::Forbid(amiga_sys::exec_base());
                    let free = (*task).tc_Flags & t::TF_LAUNCH as u8 == 0;
                    if free {
                        (*task).tc_Launch = Some(watch_launch);
                        (*task).tc_Flags |= t::TF_LAUNCH as u8;
                    }
                    amiga_sys::exec::Permit(amiga_sys::exec_base());
                    if !free {
                        eprintln!("memdiff: vhang: Shell {cli} has a launch hook already");
                        return;
                    }
                }
                amiga_sys::exec::AddIntServer(amiga_sys::exec_base(), t::INTB_VERTB as t::LONG, interrupt);
            }
            Some(signal)
        }
    };
    let mut timers = String::with_capacity(4096);
    // Room for everything, made before Forbid: nothing allocates under it.
    let mut seen: Vec<Seen> = Vec::with_capacity(96);
    let mut held: Vec<Held> = Vec::with_capacity(32);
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
    // For a kick: the looks in a row while the process stays stopped, the
    // stops seen, the first look at this one, and its launch count then.
    let (mut still, mut episode, mut first, mut last_launches) = (0u32, 0u32, String::new(), u32::MAX);
    for round in 1u32.. {
        match (&wakeup, &frames) {
            (Wakeup::Delay(ticks), _) => dos.Delay(*ticks),
            (_, Some(signal)) => {
                exec.Wait(signal.mask());
            }
            _ => unreachable!(),
        }
        seen.clear();
        held.clear();
        code.clear();
        timers.clear();
        if frames.is_some() {
            timer_lists(&mut timers);
        }
        let base = amiga_sys::exec_base() as *const t::ExecBase;
        // SAFETY: under Forbid no task starts, ends or changes lists while
        // they are read; each task's stack lies between its saved stack
        // pointer and the top exec keeps for it. Nothing here allocates.
        let (forbid, disable, this, ready, waiting, idle, dispatched, (intena, intreq)) = unsafe {
            amiga_sys::exec::Forbid(base as *mut _);
            let mut tasks = [core::ptr::null::<t::Task>(); 96];
            let mut lists = [0u8; 96];
            let mut count = 0;
            for (list, letter) in [(&raw const (*base).TaskReady, b'R'), (&raw const (*base).TaskWait, b'W')] {
                let mut node = (*list).lh_Head as *const t::Node;
                while !(*node).ln_Succ.is_null() && count < tasks.len() {
                    tasks[count] = node as *const t::Task;
                    lists[count] = letter;
                    count += 1;
                    node = (*node).ln_Succ;
                }
            }
            let this = (*base).ThisTask as u32;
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
            for (&task, &list) in tasks[..count].iter().zip(&lists) {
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
                    node: task as u32,
                    succ: (*task).tc_Node.ln_Succ as u32,
                    pred: (*task).tc_Node.ln_Pred as u32,
                    list,
                    queued: 0,
                    messages: [(0, 0); 3],
                    packet: [[0; 8]; 2],
                    packets: 0,
                };
                if one.kind == t::NT_PROCESS as u8 {
                    // Interrupts may add to the list meanwhile: read under
                    // Disable, and only so far.
                    amiga_sys::exec::Disable(base as *mut _);
                    let list = &raw const (*(task as *const t::Process)).pr_MsgPort.mp_MsgList;
                    let mut node = (*list).lh_Head as u32;
                    while one.queued < 32 && node & 1 == 0 && node > 0x400 && *(node as *const u32) != 0 {
                        if (one.queued as usize) < one.messages.len() {
                            let packet = *((node + 10) as *const u32);
                            let kind = if packet > 0x400 && packet & 1 == 0 { *((packet + 8) as *const u32) } else { u32::MAX };
                            one.messages[one.queued as usize] = (node, kind);
                        }
                        one.queued += 1;
                        node = *(node as *const u32);
                    }
                    amiga_sys::exec::Enable(base as *mut _);
                }
                // A DOS packet on its stack (a StandardPacket: the message's
                // ln_Name is the packet just after it, whose dp_Link is the
                // message): its message, ln_Pred and ln_Type (which a filing
                // system may use), type, port, Res1, Res2 and Arg1.
                let (mut at, top) = ((*task).tc_SPReg as u32 & !1, (*task).tc_SPUpper as u32);
                while one.kind == t::NT_PROCESS as u8 && at + 48 <= top && at < one.stack + 16384 && one.packets < one.packet.len() {
                    if *((at + 10) as *const u32) == at + 20 && *((at + 20) as *const u32) == at {
                        let long = |offset: u32| *((at + offset) as *const u32);
                        one.packet[one.packets] = [at, long(4), u32::from(*((at + 8) as *const u8)), long(28), long(24), long(32), long(36), long(40)];
                        one.packets += 1;
                    }
                    at += 2;
                }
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
            // DOS's list locks, and each public semaphore held or waited on.
            let semaphore = |name: [u8; 32], at: u32| {
                let s = at as *const t::SignalSemaphore;
                let mut one = Held { name, at, nest: (*s).ss_NestCount, queue: (*s).ss_QueueCount, owner: (*s).ss_Owner as u32, waiters: [0; 4], waiting: 0 };
                let mut node = (*s).ss_WaitQueue.mlh_Head as u32;
                while node & 1 == 0 && node > 0x400 && *(node as *const u32) != 0 && one.waiting < 16 {
                    if one.waiting < one.waiters.len() {
                        one.waiters[one.waiting] = *((node + 8) as *const u32);
                    }
                    one.waiting += 1;
                    node = *(node as *const u32);
                }
                one
            };
            let dos_base = amiga_sys::exec::FindName(base as *mut _, &raw const (*base).LibList as *mut _, c"dos.library".as_ptr().cast()) as *const t::DosLibrary;
            if !dos_base.is_null() && !(*dos_base).dl_Root.is_null() {
                let info = (((*(*dos_base).dl_Root).rn_Info.0 as u32) << 2) as *const t::DosInfo;
                if !info.is_null() {
                    for (name, at) in [(c"dos DevLock", &raw const (*info).di_DevLock), (c"dos EntryLock", &raw const (*info).di_EntryLock), (c"dos DeleteLock", &raw const (*info).di_DeleteLock)] {
                        held.push(semaphore(name_of(name.as_ptr().cast()), at as u32));
                    }
                }
            }
            let mut node = (*base).SemaphoreList.lh_Head as *const t::Node;
            while !(*node).ln_Succ.is_null() && held.len() < held.capacity() {
                let s = node as *const t::SignalSemaphore;
                if (*s).ss_QueueCount >= 0 || (*s).ss_NestCount != 0 {
                    held.push(semaphore(name_of((*node).ln_Name as *const u8), node as u32));
                }
                node = (*node).ln_Succ;
            }
            // INTENAR and INTREQR: what the chips ask for and what is let through.
            let chips = (core::ptr::read_volatile(0xdff01c as *const u16), core::ptr::read_volatile(0xdff01e as *const u16));
            let nest = ((*base).TDNestCnt, (*base).IDNestCnt, this, (&raw const (*base).TaskReady) as u32, (&raw const (*base).TaskWait) as u32, (*base).IdleCount, (*base).DispCount, chips);
            amiga_sys::exec::Permit(base as *mut _);
            nest
        };
        text.clear();
        let _ = writeln!(text, "memdiff hang: round {round}, exec Forbid {forbid} Disable {disable}, running {this:08x}, ready list {ready:08x}, waiting list {waiting:08x}, idle {idle} dispatched {dispatched}, intena {intena:04x} intreq {intreq:04x}");
        for one in &seen {
            let _ = write!(text, "{} {:08x} succ {:08x} pred {:08x} {:?} type {} state {} waits {:#010x} has {:#010x} forbid {} disable {}",
                one.list as char, one.node, one.succ, one.pred, show(&one.name), one.kind, one.state, one.waits, one.has, one.forbid, one.disable);
            if one.queued != 0 {
                let _ = write!(text, " queued {}", one.queued);
                for (message, kind) in &one.messages[..(one.queued as usize).min(one.messages.len())] {
                    let _ = write!(text, " {message:08x}:{}", *kind as i32);
                }
            }
            for [message, pred, node, kind, port, res1, res2, arg1] in &one.packet[..one.packets] {
                let _ = write!(text, " packet {message:08x} pred {pred:08x} ln_Type {node} type {} port {port:08x} res {} {} arg1 {arg1:08x}", *kind as i32, *res1 as i32, *res2 as i32);
            }
            let _ = write!(text, " sp {:08x}:", one.stack);
            for &address in &one.code[..one.found] {
                match code.iter().find(|&&(start, end, _, _)| (start..end).contains(&address)) {
                    Some((start, _, command, hunk)) => { let _ = write!(text, " {}:{hunk}+{:#x}", show(command), address - start); }
                    None => { let _ = write!(text, " rom:{address:06x}"); }
                }
            }
            text.push('\n');
        }
        let task_name = |task: u32| seen.iter().find(|one| one.node == task).map_or_else(|| if task == this { "(running)".into() } else { "?".into() }, |one| show(&one.name));
        for one in &held {
            let _ = write!(text, "semaphore {:?} {:08x}: nest {} queue {} owner {:08x} {:?}", show(&one.name), one.at, one.nest, one.queue, one.owner, task_name(one.owner));
            if one.waiting != 0 {
                let _ = write!(text, " {} waiting:", one.waiting);
                for &waiter in &one.waiters[..one.waiting.min(one.waiters.len())] {
                    let _ = write!(text, " {waiter:08x} {:?}", task_name(waiter & !1));
                }
            }
            text.push('\n');
        }
        text.push_str(&timers);
        // Two files in turn: one is whole if the system stops in a write.
        // Woken by frames, every look is kept, so that one taken during a
        // wait that a later look ended is still there.
        let file = if frames.is_some() { format!("{path}.{round}") } else { format!("{path}.{}", round % 2) };
        if let Err(error) = std::fs::write(file, &text) {
            eprintln!("memdiff: hang: {path}: {error}");
            if frames.is_some() {
                // The server and the hook are this program's code: it stays.
                exec.Wait(0);
            }
            return;
        }
        if let Wakeup::Frames(_, _, kick @ 1..) = wakeup {
            // SAFETY: one long word, which the launch hook writes.
            let launches = unsafe { core::ptr::read_volatile((&raw const FRAMES).cast::<u32>().add(6)) };
            if launches != last_launches || still == 0 {
                (still, episode) = (0, episode + 1);
                first.clear();
                first.push_str(&text);
            }
            last_launches = launches;
            still += 1;
            if still == kick {
                let kicked = format!("memdiff hang: stop {episode}: {still} looks in a row without the process getting the CPU; the first and the last\n{first}\n{text}");
                if let Err(error) = std::fs::write(format!("SYS:w.kick{episode}"), kicked) {
                    eprintln!("memdiff: hang: SYS:w.kick{episode}: {error}");
                }
            }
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

/// Frees the block holding a listed library's name, as a disk library whose
/// code is unloaded while it is still on exec's list leaves it: what `munge`
/// reports as freed while listed, and `gutted` lists.
fn freed_name() {
    const NAME: &[u8] = b"novus-freed-name.library\0";
    const NAME_SIZE: u32 = 32;
    const SIZE: u32 = size_of::<t::Library>() as u32;
    let exec = amiga_sys::exec_base();
    // SAFETY: the library is complete enough for AddLibrary and FindName, is
    // taken off the list before it is freed, and is never opened; each block
    // is freed once with the size it was made with.
    unsafe {
        let name = amiga_sys::exec::AllocMem(exec, NAME_SIZE, t::MEMF_ANY).cast::<u8>();
        let library = amiga_sys::exec::AllocMem(exec, SIZE, t::MEMF_CLEAR).cast::<t::Library>();
        if name.is_null() || library.is_null() {
            println!("memdiff: freed-name: an allocation failed");
            if !name.is_null() {
                amiga_sys::exec::FreeMem(exec, name.cast(), NAME_SIZE);
            }
            if !library.is_null() {
                amiga_sys::exec::FreeMem(exec, library.cast(), SIZE);
            }
            return;
        }
        core::ptr::copy_nonoverlapping(NAME.as_ptr(), name, NAME.len());
        (*library).lib_Node.ln_Type = t::NT_LIBRARY as _;
        (*library).lib_Node.ln_Name = name.cast();
        (*library).lib_Version = 1;
        amiga_sys::exec::AddLibrary(exec, library);
        amiga_sys::exec::FreeMem(exec, name.cast(), NAME_SIZE);
        gutted(false);
        amiga_sys::exec::Forbid(exec);
        amiga_sys::exec::Remove(exec, library.cast());
        amiga_sys::exec::Permit(exec);
        amiga_sys::exec::FreeMem(exec, library.cast(), SIZE);
    }
}

/// Lists each library or device on exec's lists that is gutted: its base,
/// its name, or the code its Open, Close or Expunge vector jumps to is in
/// free memory, or its name is not text, as when its code was unloaded
/// while it stayed listed. The next call through it runs whatever is there.
/// Returns how many it listed. With `all`, lists every node, gutted or not.
fn gutted(all: bool) -> usize {
    /// Base in free memory, name in free memory, a vector into free memory,
    /// name not text.
    const WHY: [&str; 4] = ["base", "name", "Open, Close or Expunge code", "name not text"];
    struct Found {
        node: usize,
        kind: &'static str,
        version: u16,
        revision: u16,
        open: u16,
        flags: u8,
        name: [u8; 24],
        why: u8,
    }
    let exec = amiga_sys::exec_base();
    let base = exec as *const t::ExecBase;
    // Room made before Forbid: nothing is allocated while the free lists are walked.
    let mut found: Vec<Found> = Vec::with_capacity(128);
    let mut checked = 0;
    // SAFETY: under Forbid exec's lists and free lists hold still, and
    // nothing here allocates; every node read is listed, and a gutted one's
    // memory is still RAM.
    unsafe {
        amiga_sys::exec::Forbid(exec);
        let free = |address: usize| {
            let mut header = (*base).MemList.lh_Head as *const t::MemHeader;
            while !(*header).mh_Node.ln_Succ.is_null() {
                let mut chunk = (*header).mh_First as *const t::MemChunk;
                while !chunk.is_null() {
                    if address.wrapping_sub(chunk as usize) < (*chunk).mc_Bytes as usize {
                        return true;
                    }
                    chunk = (*chunk).mc_Next;
                }
                header = (*header).mh_Node.ln_Succ as *const t::MemHeader;
            }
            false
        };
        for (list, kind) in [(&raw const (*base).LibList, "library"), (&raw const (*base).DeviceList, "device")] {
            let mut node = (*list).lh_Head;
            while !(*node).ln_Succ.is_null() && found.len() < found.capacity() {
                let library = node as *const t::Library;
                let name = (*node).ln_Name as usize;
                let mut text = [0u8; 24];
                let mut readable = name != 0;
                for (index, byte) in text.iter_mut().enumerate() {
                    if name == 0 {
                        break;
                    }
                    *byte = *(name as *const u8).add(index);
                    if *byte == 0 {
                        readable &= index > 0;
                        break;
                    }
                    readable &= (0x20..0x7f).contains(byte);
                }
                let mut why = u8::from(free(library as usize));
                why |= u8::from(name != 0 && free(name)) << 1;
                for vector in 1..=3 {
                    let entry = library as usize - 6 * vector;
                    if usize::from((*library).lib_NegSize) >= 6 * vector && *(entry as *const u16) == 0x4ef9 && free((*((entry + 2) as *const u32)) as usize) {
                        why |= 4;
                    }
                }
                why |= u8::from(!readable) << 3;
                checked += 1;
                if why != 0 || all {
                    let (version, revision, open, flags) = ((*library).lib_Version, (*library).lib_Revision, (*library).lib_OpenCnt, (*library).lib_Flags);
                    found.push(Found { node: node as usize, kind, version, revision, open, flags, name: text, why });
                }
                node = (*node).ln_Succ;
            }
        }
        amiga_sys::exec::Permit(exec);
    }
    for entry in &found {
        let name: String = entry.name.iter().take_while(|&&byte| byte != 0).map(|&byte| if (0x20..0x7f).contains(&byte) { byte as char } else { '.' }).collect();
        let why: Vec<&str> = (0..4).filter(|bit| entry.why & (1 << bit) != 0).map(|bit| WHY[bit]).collect();
        let why = if why.is_empty() { "whole".to_string() } else { why.join(", ") };
        println!(
            "memdiff: gutted: {} {:08x} {name:?} {}.{} open {} flags {:#04x}: {}",
            entry.kind,
            entry.node,
            entry.version,
            entry.revision,
            entry.open,
            entry.flags,
            why
        );
    }
    let count = found.iter().filter(|entry| entry.why != 0).count();
    println!("memdiff: gutted: {count} of {checked} listed");
    count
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

/// Waits about a tick `rounds` times in each of the ways `kinds` names: `d`
/// a DOS Delay(1), `v` a UNIT_VBLANK request of 20000 µs, `m` a UNIT_MICROHZ
/// request of 1000 µs, each started with SendIO and taken back with WaitIO.
/// The round goes out every `every` rounds, so a wait that never ends shows
/// as output that stops: the last line names the round and the kind.
/// `memdiff loads ROUNDS EVERY KINDS FILE`: loads FILE ROUNDS times in each
/// of the ways KINDS names (`l` LoadSeg and UnLoadSeg, `f` the same inside
/// Forbid, `r` Open, Read to the end and Close), printing the round every
/// EVERY rounds: a load that never ends stops the output.
fn loads(rounds: u32, every: u32, kinds: &str, file: &str) {
    let exec = Exec::open(37).expect("exec");
    let dos = Dos::open(37).expect("dos");
    let name = std::ffi::CString::new(file).expect("file name");
    let mut buffer = vec![0u8; 65536];
    println!("memdiff loads: {rounds} rounds of {kinds} on {file}");
    for round in 1..=rounds {
        for kind in kinds.chars() {
            if round % every == 0 {
                println!("round {round} {kind}");
            }
            let done = match kind {
                'r' => dos.Open(&name, amiga_sys::dos::OpenMode::Old).is_ok_and(|handle| {
                    while dos.Read(&handle, &mut buffer).is_ok_and(|read| read != 0) {}
                    true
                }),
                _ => {
                    let forbidden = (kind == 'f').then(|| exec.Forbid());
                    // SAFETY: the file is a load module the system itself loads.
                    let loaded = unsafe { dos.LoadSeg(&name) }.is_ok();
                    if let Some(forbidden) = forbidden {
                        exec.Permit(forbidden);
                    }
                    loaded
                }
            };
            if !done {
                println!("round {round} {kind}: {file} failed");
                std::process::exit(20);
            }
        }
    }
    println!("memdiff loads: done");
}

fn timers(rounds: u32, every: u32, kinds: &str) {
    use amiga_sys::timer::{Command, Unit};
    let exec = Exec::open(37).expect("exec");
    let dos = Dos::open(37).expect("dos");
    let open = |unit| exec.CreateMsgPort().and_then(|port| exec.CreateIORequest(port)).and_then(|request| exec.OpenDevice(unit, request).ok());
    let (Some(mut vblank), Some(mut micro)) = (open(Unit::VBlank), open(Unit::MicroHz)) else {
        eprintln!("memdiff: timer.device does not open");
        std::process::exit(20);
    };
    println!("memdiff timers: {rounds} rounds of {kinds}");
    for round in 1..=rounds {
        for kind in kinds.chars() {
            if round % every == 0 {
                println!("round {round} {kind}");
            }
            let (timer, micros) = match kind {
                'd' => {
                    dos.Delay(1);
                    continue;
                }
                'v' => (&mut vblank, 20_000),
                _ => (&mut micro, 1000),
            };
            if !exec.SendIO(timer, Command::AddRequest(t::timeval { tv_secs: 0, tv_micro: micros })) || exec.WaitIO(timer) != Some(0) {
                println!("round {round} {kind}: the request failed");
                std::process::exit(20);
            }
        }
    }
    println!("memdiff timers: done");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["watch", path] => watch(path),
        ["take"] => signal(t::SIGBREAKF_CTRL_F),
        ["run", ref command @ ..] if !command.is_empty() => run(&shell_line(command)),
        ["stop"] => signal(t::SIGBREAKF_CTRL_C),
        ["leak"] => leak(),
        ["freed-name"] => freed_name(),
        ["gutted", ref rest @ ..] if rest.is_empty() || rest == ["all"] => {
            if gutted(!rest.is_empty()) != 0 {
                std::process::exit(20);
            }
        }
        ["loads", rounds, every, kinds, file] => match (rounds.parse::<u32>(), every.parse::<u32>()) {
            (Ok(rounds), Ok(every)) if every > 0 && !kinds.is_empty() && kinds.chars().all(|kind| "lfr".contains(kind)) => loads(rounds, every, kinds, file),
            _ => {
                eprintln!("memdiff: loads takes rounds, rounds between lines, kinds from l, f and r, and a file");
                std::process::exit(20);
            }
        },
        ["timers", rounds, every, kinds] => match (rounds.parse::<u32>(), every.parse::<u32>()) {
            (Ok(rounds), Ok(every)) if every > 0 && !kinds.is_empty() && kinds.chars().all(|kind| "dvm".contains(kind)) => timers(rounds, every, kinds),
            _ => {
                eprintln!("memdiff: timers takes rounds, rounds between lines, and kinds of wait from d, v and m");
                std::process::exit(20);
            }
        },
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
        ["munge", ref rest @ ..] if !rest.is_empty() => munge(rest[0], &rest[1..]),
        ["hang", ticks, path] => match ticks.parse::<u32>() {
            Ok(ticks) if ticks > 0 => hang(Wakeup::Delay(ticks), path),
            _ => {
                eprintln!("memdiff: hang takes a number of ticks from 1, then a file");
                std::process::exit(20);
            }
        },
        ["vhang", frames, path, ref rest @ ..] if rest.len() <= 2 => match (frames.parse::<u32>(), rest.first().map_or(Ok(0), |cli| cli.parse::<u32>()), rest.get(1).map_or(Ok(0), |kick| kick.parse::<u32>())) {
            (Ok(frames), Ok(cli), Ok(kick)) if frames > 0 && (cli != 0 || kick == 0) => hang(Wakeup::Frames(frames, cli, kick), path),
            _ => {
                eprintln!("memdiff: vhang takes a number of vertical blanks from 1, a file, then maybe a Shell number and a number of looks");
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
            eprintln!("usage: memdiff watch FILE | take | stop | who ADDRESS LENGTH | run COMMAND | fail [+N] PROGRAM ARGS | starve [+N] PROGRAM ARGS | time [-n N] PROGRAM ARGS | sleep TICKS | hang TICKS FILE | munge [--yield] PROGRAM ARGS");
            std::process::exit(20);
        }
    }
}
