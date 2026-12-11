//! What the SDK's owners cost beside the raw calls they wrap. Each timing row
//! makes and drops one resource through the raw L1 vectors, then through the
//! safe L1 owner (std for the last row), for as many pairs as take the raw
//! ones half a second; times are microseconds per pair. Each memory row
//! holds that many of each and reports the free memory one takes.
//!
//! `ownerbench [row-prefix]` runs the rows; `ownerbench class PATH [CALLS]`
//! instead times CALLS (100000) DoMethodA OM_GET calls on an object of the
//! boopsi-stub.image class loaded from PATH, to compare two builds of it.
//! Exec opens a library only under its own name, so keep each build's file
//! name and put them in different directories: `ownerbench class old/boopsi-stub.image`.

use amiga_sys::dos::{Access, OpenMode};
use amiga_sys::{Dos, Exec, alib, dos, exec, exec_base, intuition, types as t};
use std::ffi::{CStr, CString};
use std::hint::black_box;
use std::time::{Duration, Instant};

const FILE: &CStr = c"RAM:ownerbench.tmp";
const RAM: &CStr = c"RAM:";
/// boopsi-stub's fill pen attribute.
const FILL_PEN: u32 = 0x8550_0001;

fn filtered(name: &str) -> bool {
    std::env::args().nth(1).is_some_and(|chosen| !name.starts_with(&chosen))
}

/// Microseconds per call of `op`, over `count` calls.
fn time(count: u32, mut op: impl FnMut()) -> f64 {
    let start = Instant::now();
    for _ in 0..count {
        op();
    }
    start.elapsed().as_secs_f64() * 1e6 / f64::from(count)
}

/// Calls that take `op` at least half a second, doubling from 64.
fn calibrate(mut op: impl FnMut()) -> u32 {
    let mut count = 64;
    loop {
        let start = Instant::now();
        for _ in 0..count {
            op();
        }
        if start.elapsed() >= Duration::from_millis(500) {
            return count;
        }
        count *= 2;
    }
}

fn row(name: &str, mut raw: impl FnMut(), mut sdk: impl FnMut()) {
    if filtered(name) {
        return;
    }
    let count = calibrate(&mut raw);
    let (raw, sdk) = (time(count, &mut raw), time(count, &mut sdk));
    let delta = sdk - raw;
    println!("{name:<22}{count:>7}{raw:>9.2}{sdk:>9.2}{delta:>+8.2}{:>+7.1}%", delta * 100.0 / raw);
}

fn avail() -> u32 {
    // SAFETY: AvailMem only reads the memory lists.
    unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) }
}

/// Free memory each of `count` values from `make` takes while held.
fn held<T>(count: usize, mut make: impl FnMut() -> T, release: impl FnMut(T)) -> f64 {
    let mut values = Vec::with_capacity(count);
    let before = avail();
    for _ in 0..count {
        values.push(make());
    }
    let after = avail();
    values.into_iter().for_each(release);
    (f64::from(before) - f64::from(after)) / count as f64
}

fn memory<R, S>(name: &str, count: usize, raw: impl FnMut() -> R, release: impl FnMut(R), sdk: impl FnMut() -> S) {
    if filtered(name) {
        return;
    }
    let (raw, sdk) = (held(count, raw, release), held(count, sdk, drop));
    println!("{name:<22}{count:>7}{raw:>9.1}{sdk:>9.1}{:>+8.1}", sdk - raw);
}

fn owners() {
    let exec = Exec::open(37).expect("exec.library");
    let dos = Dos::open(37).expect("dos.library");
    let (e, d) = (exec.as_raw(), dos.as_raw());
    std::fs::write("RAM:ownerbench.tmp", b"ownerbench").expect("cannot write RAM:ownerbench.tmp");
    // SAFETY, raw closures: each frees what it made, and only that.
    let raw_open = || unsafe {
        let file = dos::Open(d, FILE.as_ptr().cast(), t::MODE_OLDFILE as t::LONG);
        assert!(!file.is_null(), "Open RAM:ownerbench.tmp");
        file
    };
    let raw_close = |file| unsafe {
        dos::Close(d, file);
    };

    println!("{:<22}{:>7}{:>9}{:>9}{:>8}{:>8}", "make and drop", "pairs", "raw us", "sdk us", "+us", "+%");
    row(
        "AllocMem 64/FreeMem",
        || unsafe {
            let memory = exec::AllocMem(e, 64, t::MEMF_ANY);
            if !memory.is_null() {
                exec::FreeMem(e, black_box(memory), 64);
            }
        },
        || drop(black_box(exec.AllocMem(64, t::MEMF_ANY))),
    );
    row(
        "CreateMsgPort/Delete",
        || unsafe {
            let port = exec::CreateMsgPort(e);
            if !port.is_null() {
                exec::DeleteMsgPort(e, black_box(port));
            }
        },
        || drop(black_box(exec.CreateMsgPort())),
    );
    row(
        "Lock/UnLock RAM:",
        || unsafe {
            let lock = dos::Lock(d, RAM.as_ptr().cast(), t::ACCESS_READ as t::LONG);
            if !lock.is_null() {
                dos::UnLock(d, black_box(lock));
            }
        },
        || drop(black_box(dos.Lock(RAM, Access::Read))),
    );
    row("Open/Close RAM: file", || raw_close(black_box(raw_open())), || drop(black_box(dos.Open(FILE, OpenMode::Old))));
    row("std File open/drop", || raw_close(black_box(raw_open())), || drop(black_box(std::fs::File::open("RAM:ownerbench.tmp"))));

    println!("{:<22}{:>7}{:>9}{:>9}{:>8}", "held, bytes each", "count", "raw", "sdk", "+");
    memory(
        "AllocMem 64",
        100,
        || unsafe {
            let memory = exec::AllocMem(e, 64, t::MEMF_ANY);
            assert!(!memory.is_null(), "AllocMem");
            memory
        },
        |memory| unsafe { exec::FreeMem(e, memory, 64) },
        || exec.AllocMem(64, t::MEMF_ANY).expect("AllocMem"),
    );
    // ponytail: 8, not 100: each port takes one of the task's 16 user signals.
    memory(
        "CreateMsgPort",
        8,
        || unsafe {
            let port = exec::CreateMsgPort(e);
            assert!(!port.is_null(), "CreateMsgPort");
            port
        },
        |port| unsafe { exec::DeleteMsgPort(e, port) },
        || exec.CreateMsgPort().expect("CreateMsgPort"),
    );
    memory(
        "Lock RAM:",
        100,
        || unsafe {
            let lock = dos::Lock(d, RAM.as_ptr().cast(), t::ACCESS_READ as t::LONG);
            assert!(!lock.is_null(), "Lock RAM:");
            lock
        },
        |lock| unsafe { dos::UnLock(d, lock) },
        || dos.Lock(RAM, Access::Read).expect("Lock RAM:"),
    );
    memory("Open RAM: file", 100, raw_open, raw_close, || dos.Open(FILE, OpenMode::Old).expect("Open"));
    memory("std File open", 100, raw_open, raw_close, || std::fs::File::open("RAM:ownerbench.tmp").expect("std File"));
    let _ = std::fs::remove_file("RAM:ownerbench.tmp");
}

/// A request Exec cannot satisfy makes it expunge every unused library, so
/// that another build of the class can be loaded under the same name.
fn flush() {
    // SAFETY: the allocation fails; one that did not is freed.
    unsafe {
        let memory = exec::AllocMem(exec_base(), 0x7fff_fff0, t::MEMF_PUBLIC);
        if !memory.is_null() {
            exec::FreeMem(exec_base(), memory, 0x7fff_fff0);
        }
    }
}

fn class(path: &str, calls: u32) {
    let Ok(name) = CString::new(path) else { return println!("bad path {path}") };
    flush();
    let e = exec_base();
    // SAFETY: every library opened is closed, the object disposed, and the
    // OM_GET message points to storage that outlives the calls.
    unsafe {
        let class = exec::OpenLibrary(e, name.as_ptr().cast(), 1);
        let intuition = exec::OpenLibrary(e, c"intuition.library".as_ptr().cast(), 37);
        let tags = [
            t::TagItem { ti_Tag: t::IA_Width, ti_Data: 16 },
            t::TagItem { ti_Tag: t::IA_Height, ti_Data: 8 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        let object = if class.is_null() || intuition.is_null() {
            core::ptr::null_mut()
        } else {
            intuition::NewObjectA(intuition.cast(), core::ptr::null_mut(), c"boopsi-stub.image".as_ptr().cast(), tags.as_ptr())
        };
        if object.is_null() {
            println!("cannot open {path} or make a boopsi-stub.image object");
        } else {
            let mut pen = 0u32;
            let mut get = [t::OM_GET, FILL_PEN, (&raw mut pen) as u32];
            let start = Instant::now();
            for _ in 0..calls {
                black_box(alib::DoMethodA(object.cast(), get.as_mut_ptr().cast()));
            }
            let micros = start.elapsed().as_secs_f64() * 1e6 / f64::from(calls);
            println!("{path:<22}{calls:>7} OM_GET {micros:>7.2} us per call  [pen {pen}]");
            intuition::DisposeObject(intuition.cast(), object);
        }
        if !intuition.is_null() {
            exec::CloseLibrary(e, intuition);
        }
        if !class.is_null() {
            exec::CloseLibrary(e, class);
        }
    }
    flush();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.as_slice() {
        [_, mode, path, rest @ ..] if mode == "class" => {
            class(path, rest.first().and_then(|calls| calls.parse().ok()).unwrap_or(100_000));
        }
        _ => owners(),
    }
}
