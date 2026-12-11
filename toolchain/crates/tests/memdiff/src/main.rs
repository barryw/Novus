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
//!
//! Everything the watcher uses is allocated before the first record, so its
//! own memory never moves. Run `Avail FLUSH` before each record, so that
//! fonts, libraries and devices no one has open are gone. FILE's own blocks
//! show as allocated when it is on the RAM disk, starting `memdiff:`.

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

/// Writes what was free in `then` and is allocated in `now`.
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
        ["who", start, length] => match (u32::from_str_radix(start, 16), length.parse()) {
            (Ok(start), Ok(length)) => who(start, length),
            _ => {
                eprintln!("memdiff: who takes a hexadecimal address and a length");
                std::process::exit(20);
            }
        },
        _ => {
            eprintln!("usage: memdiff watch FILE | take | stop | who ADDRESS LENGTH | run COMMAND");
            std::process::exit(20);
        }
    }
}
