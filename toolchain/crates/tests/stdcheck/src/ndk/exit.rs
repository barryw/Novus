//! What a program holds is given back however it ends: when it panics,
//! calls `process::exit`, is broken with Ctrl-C, or forgets its owners and
//! returns; and a forgotten owner is given back when what it was made from is
//! dropped.

use crate::Check;
use amiga_core::args::{ArgKind, ArgSpec, ArgValues, ReadArgs};
use amiga_sys::dos::{Access, ExAllControl, ExAllType, NotifyBy};
use amiga_sys::types as t;
use amiga_sys::commodities::{BrokerError, NewBroker};
use amiga_sys::misc::Unit;
use amiga_sys::{Commodities, Dos, Exec, Icon, Iffparse, Misc, Rexxsyslib};
use amiga_sys::rexxsyslib::{Arrived, Port};
use amiga_sys::timer::{Command as TimerCommand, Unit as TimerUnit};
use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::CStr;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const FILE: &CStr = c"T:novus-exit";
/// A directory the child searches and scans, with more entries than one
/// small `ExAll` call takes.
const DIRECTORY: &CStr = c"T:novus-exit-dir";
const PORT: &CStr = c"NOVUS-EXIT";
/// The misc.resource units the child may take, the least used first.
const UNITS: [Unit; 4] = [Unit::ParallelBits, Unit::SerialBits, Unit::ParallelPort, Unit::SerialPort];
const BROKER: &CStr = c"novus exit";
/// The volumes in the DOS list, locked for reading by the child.
const VOLUMES: u32 = t::LDF_VOLUMES;
/// Local variables a nested command makes, changes and deletes.
const VARIABLES: [&CStr; 3] = [c"NOVUS_EXIT_NEW", c"NOVUS_EXIT_CHANGED", c"NOVUS_EXIT_DELETED"];
/// The length of the argument a nested command parses: an allocation of
/// this size is made only when the parsed value is copied out.
const ARGUMENT: usize = 4000;

/// The allocator of this program: the system's, which [`arm`] makes end the
/// program at a chosen allocation. A command nested in this process uses it
/// to end inside a call that changed something for its length, where
/// nothing else would end it.
struct Trap;

#[global_allocator]
static ALLOCATOR: Trap = Trap;

/// The size of the allocation that ends the program: zero for any size,
/// `usize::MAX` for none.
static TRAP_SIZE: AtomicUsize = AtomicUsize::new(usize::MAX);
static TRAP_CODE: AtomicI32 = AtomicI32::new(0);
/// A [`TRAP_CODE`] that fails the allocation instead, which std answers by
/// ending the program.
const FAIL: i32 = i32::MIN;

/// Ends the program with `code` at the next allocation of `size` bytes, or
/// of any size when `size` is zero; with [`FAIL`], fails that allocation.
fn arm(size: usize, code: i32) {
    TRAP_CODE.store(code, Ordering::Relaxed);
    TRAP_SIZE.store(size, Ordering::Release);
}

/// True if this allocation is to fail.
fn spring(size: usize) -> bool {
    let armed = TRAP_SIZE.load(Ordering::Acquire);
    if armed != usize::MAX && (armed == 0 || armed == size) {
        TRAP_SIZE.store(usize::MAX, Ordering::Relaxed);
        match TRAP_CODE.load(Ordering::Relaxed) {
            FAIL => return true,
            code => std::process::exit(code),
        }
    }
    false
}

// SAFETY: every call is passed on to the system allocator unchanged, or
// fails as an allocator may.
unsafe impl GlobalAlloc for Trap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if spring(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: as the caller promises.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if spring(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: as the caller promises.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if spring(size) {
            return std::ptr::null_mut();
        }
        // SAFETY: as the caller promises.
        unsafe { System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: as the caller promises.
        unsafe { System.dealloc(pointer, layout) }
    }
}

/// One string, the rest of the line, read by amiga-core's `ReadArgs`.
struct Line;

impl ReadArgs for Line {
    fn arg_specs() -> &'static [ArgSpec] {
        &[ArgSpec { name: "LINE", aliases: &[], kind: ArgKind::String, required: true, keyword: false, rest: true }]
    }

    fn arg_help() -> Option<&'static str> {
        None
    }

    fn from_arg_values(values: &mut ArgValues) -> Self {
        let _ = values.string(0);
        Line
    }
}

/// A Workbench start message naming `name`, for `ArgArrayInit`, which
/// reads only its one argument.
fn startup(argument: &mut t::WBArg) -> t::WBStartup {
    // SAFETY: a WBStartup of zeros is valid.
    let mut startup: t::WBStartup = unsafe { core::mem::zeroed() };
    startup.sm_NumArgs = 1;
    startup.sm_ArgList = argument;
    startup
}

/// The argument naming FILE, whose icon `ArgArrayInit` reads.
fn file_argument() -> t::WBArg {
    t::WBArg { wa_Lock: t::BPTR::NULL, wa_Name: FILE.as_ptr().cast_mut().cast() }
}

pub fn check() -> Check {
    let exec = Exec::open(37).map_err(crate::text)?;
    let dos = Dos::open(37).map_err(crate::text)?;
    fs::write("T:novus-exit", b"held").map_err(crate::text)?;
    let exclusive = || dos.Lock(FILE, Access::Write).is_ok();

    // A lock forgotten is unlocked when the handle it came from is dropped.
    let other = Dos::open(37).map_err(crate::text)?;
    std::mem::forget(other.Lock(FILE, Access::Read).map_err(crate::text)?);
    ensure!(!exclusive());
    drop(other);
    ensure!(exclusive());

    // A lock given up is the caller's: neither the handle's drop nor exit
    // releases it.
    let other = Dos::open(37).map_err(crate::text)?;
    // SAFETY: the raw UnLock below releases the lock once.
    let raw = unsafe { other.Lock(FILE, Access::Read).map_err(crate::text)?.into_raw() };
    drop(other);
    ensure!(!exclusive());
    // SAFETY: into_raw gave up this lock, which nothing else releases.
    unsafe { amiga_sys::dos::UnLock(dos.as_raw(), raw) };
    ensure!(exclusive());

    // Memory, a pool and a signal forgotten go when the handle they came
    // from is dropped.
    let me = exec.FindTask(None).ok_or("FindTask(NULL) returned NULL")?;
    // SAFETY: the calling task's own structure.
    let signals = || unsafe { (*me.as_ptr()).tc_SigAlloc };
    let (free, before) = (exec.AvailMem(t::MEMF_ANY), signals());
    let other = Exec::open(37).map_err(crate::text)?;
    std::mem::forget(other.AllocMem(8192, t::MEMF_ANY).ok_or("AllocMem failed")?);
    std::mem::forget(other.AllocVec(8192, t::MEMF_ANY).ok_or("AllocVec failed")?);
    let pool = other.CreatePool(t::MEMF_ANY, 8192, 4096).ok_or("CreatePool failed")?;
    std::mem::forget(other.AllocPooled(&pool, 6000).ok_or("AllocPooled failed")?);
    std::mem::forget(pool);
    std::mem::forget(other.AllocSignal(-1).ok_or("AllocSignal failed")?);
    let held = (exec.AvailMem(t::MEMF_ANY), signals());
    drop(other);
    let after = (exec.AvailMem(t::MEMF_ANY), signals());
    if held.0 + 22_000 > free || held.1 == before || after.0 + 2048 < free || after.1 != before {
        return Err(format!("line {}: free {free}, {} held, {} after; signals {before:#x}, {:#x} held, {:#x} after", line!(), held.0, after.0, held.1, after.1));
    }

    // A child holding a shared lock, a public port, a library open, the DOS
    // list, a timer request in progress, a search and a scan of a directory,
    // a notification, two tool type arrays, a misc unit, a commodities
    // broker and a command it has not answered gives each back however it
    // ends, through amiga-sys and through amiga-core's own owners.
    fs::create_dir_all("T:novus-exit-dir").map_err(crate::text)?;
    for index in 0..24 {
        fs::write(format!("T:novus-exit-dir/f{index:02}"), b"x").map_err(crate::text)?;
    }
    let directory_free = || dos.Lock(DIRECTORY, Access::Write).is_ok();
    // Each tool type array holds icon.library open. The child reads them
    // from an icon beside FILE, which is written only when there is an
    // icon.library: without one the child makes neither array.
    let icon = Icon::open(37).ok();
    if let Some(icon) = &icon {
        // SAFETY: a default tool icon, written beside the file and freed.
        unsafe {
            let object = amiga_sys::icon::GetDefDiskObject(icon.as_raw(), t::WBTOOL as i32);
            ensure!(!object.is_null());
            let written = amiga_sys::icon::PutDiskObject(icon.as_raw(), FILE.as_ptr().cast(), object) != 0;
            amiga_sys::icon::FreeDiskObject(icon.as_raw(), object);
            ensure!(written);
        }
    }
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let icon_opens = || icon.as_ref().map_or(0, |icon| unsafe { (*icon.as_raw().cast::<t::Library>()).lib_OpenCnt });
    let (icon_baseline, arrays) = (icon_opens(), if icon.is_some() { 2 } else { 0 });
    let iff = Iffparse::open(36).map_err(crate::text)?;
    let rexx = Rexxsyslib::open(36).map_err(crate::text)?;
    let cx = Commodities::open(37).map_err(crate::text)?;
    // The child's broker is in the commodities list: one of its name is refused.
    let broker_listed = || matches!(cx.CxBroker(new_broker(None)), Err(BrokerError::Dup));
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let opens = || unsafe { (*iff.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let baseline = opens();
    let list_free = || dos.AttemptLockDosList(VOLUMES | t::LDF_WRITE).is_some();
    let timer_opens = || {
        let _forbidden = exec.Forbid();
        // SAFETY: the device list cannot change under Forbid, and
        // timer.device is always in it.
        unsafe {
            let list = &raw mut (*exec.as_raw()).DeviceList;
            let device = amiga_sys::exec::FindName(exec.as_raw(), list, c"timer.device".as_ptr().cast());
            (*device.cast::<t::Library>()).lib_OpenCnt
        }
    };
    // std opens timer.device for its first Instant::now and keeps it open.
    let _ = Instant::now();
    let timers = timer_opens();
    // The misc.resource units free now: the child takes the first of them,
    // with a name in its own code, which is gone once it has ended.
    let misc = Misc::open().ok();
    let unit_free = |unit| misc.as_ref().is_some_and(|misc| misc.AllocMiscResource(unit, c"novus-exit").is_ok());
    let units: Vec<Unit> = UNITS.into_iter().filter(|&unit| unit_free(unit)).collect();
    let units_free = || units.iter().filter(|&&unit| unit_free(unit)).count();
    let program = env::current_exe().map_err(crate::text)?;
    for (mode, code) in [("panic", 20), ("exit", 7), ("forget", 0), ("break", 5)] {
        let mut child = Command::new(&program).args(["--novus-child-hold", mode]).spawn().map_err(crate::text)?;
        let started = Instant::now();
        let port = loop {
            if let Some(port) = exec.FindPort(PORT) {
                break port;
            }
            if started.elapsed() > Duration::from_secs(20) || child.try_wait().map_err(crate::text)?.is_some() {
                let _ = child.kill();
                return Err(format!("{mode}: the child did not take hold"));
            }
            thread::sleep(Duration::from_millis(20));
        };
        // A command for the child, which it takes and holds unanswered.
        let replies = exec.CreateMsgPort().ok_or("no reply port")?;
        // SAFETY: the message is made for the reply port, which outlives it,
        // and sent to the child's port, valid until the child is signalled.
        let command = unsafe {
            let message = amiga_sys::rexxsyslib::CreateRexxMsg(rexx.as_raw(), replies.as_raw().as_ptr(), std::ptr::null(), std::ptr::null());
            ensure!(!message.is_null());
            (*message).rm_Action = t::RXCOMM as i32;
            (*message).rm_Args[0] = amiga_sys::rexxsyslib::CreateArgstring(rexx.as_raw(), b"hold".as_ptr(), 4);
            amiga_sys::exec::PutMsg(exec.as_raw(), port.as_ptr(), message.cast());
            message
        };
        let taken = || {
            let _forbidden = exec.Forbid();
            // SAFETY: the child's port is valid until it is signalled; its list does not change under Forbid.
            unsafe {
                let list = &raw mut (*port.as_ptr()).mp_MsgList;
                (*list).lh_TailPred == list.cast()
            }
        };
        while !taken() {
            if started.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                return Err(format!("{mode}: the child did not take the command"));
            }
            thread::sleep(Duration::from_millis(20));
        }
        // Everything is held before the child ends.
        if exclusive() || opens() != baseline + 2 || list_free() || timer_opens() < timers + 2 || directory_free() || icon_opens() != icon_baseline + arrays || !broker_listed() || exec.GetMsg(&replies).is_some() {
            let _ = child.kill();
            return Err(format!("{mode}: while held: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}, directory locked {}, icon.library opens {} of {icon_baseline}, broker {}", !exclusive(), opens(), !list_free(), timer_opens(), !directory_free(), icon_opens(), broker_listed()));
        }
        if !units.is_empty() && units_free() == units.len() {
            return Err(format!("{mode}: the child holds none of the misc units {units:?}"));
        }
        if mode == "break" {
            child.kill().map_err(crate::text)?;
        } else {
            // SAFETY: the port is the child's, which waits on Ctrl-D until
            // signalled; its task stays until it has had the signal.
            unsafe { amiga_sys::exec::Signal(amiga_sys::exec_base(), (*port.as_ptr()).mp_SigTask.cast(), t::SIGBREAKF_CTRL_D) };
        }
        let status = child.wait().map_err(crate::text)?;
        if status.code() != Some(code) {
            return Err(format!("{mode}: the child returned {:?}, not {code}", status.code()));
        }
        if exec.FindPort(PORT).is_some() {
            return Err(format!("{mode}: the public port is still listed"));
        }
        if !exclusive() || opens() != baseline || !list_free() || timer_opens() != timers || !directory_free() || icon_opens() != icon_baseline || units_free() != units.len() || broker_listed() {
            return Err(format!("{mode}: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}, directory locked {}, icon.library opens {} of {icon_baseline}, misc units free {} of {}, broker {}", !exclusive(), opens(), !list_free(), timer_opens(), !directory_free(), icon_opens(), units_free(), units.len(), broker_listed()));
        }
        // The command came back, answered with RC_FATAL. One that never
        // comes back is left, not waited for.
        let answer = exec.GetMsg(&replies).map(|message| {
            // SAFETY: the command is back and this program's again; it is read
            // and deleted once, with its argument string.
            unsafe {
                let result = (*message.as_ptr().cast::<t::RexxMsg>()).rm_Result1;
                amiga_sys::rexxsyslib::ClearRexxMsg(rexx.as_raw(), command, 1);
                amiga_sys::rexxsyslib::DeleteRexxMsg(rexx.as_raw(), command);
                result
            }
        });
        if answer != Some(t::RC_FATAL as i32) {
            return Err(format!("{mode}: the held command came back with {answer:?}"));
        }
        // A change the child's notification would have been told of: the
        // filing system would signal a task that is gone had it not been ended.
        fs::write("T:novus-exit", b"changed").map_err(crate::text)?;
    }

    // The checks below report every failure, not only the first.
    let mut failures = Vec::new();

    // ArgArrayDone frees what the calling task's own ArgArrayInit made: one
    // task's call does not free another's, and after both nothing is held.
    if icon.is_some() {
        let before = icon_opens();
        let mut argument = file_argument();
        let mut start = startup(&mut argument);
        // SAFETY: the start message and its argument outlive the call; the array is not read.
        unsafe { amiga_sys::alib::ArgArrayInit(0, (&raw mut start).cast()) };
        let (made, made_there) = mpsc::channel();
        let (finish, finish_there) = mpsc::channel::<()>();
        let other = thread::spawn(move || {
            let mut argument = file_argument();
            let mut start = startup(&mut argument);
            // SAFETY: as above, on this thread's own task.
            unsafe { amiga_sys::alib::ArgArrayInit(0, (&raw mut start).cast()) };
            let _ = made.send(());
            let _ = finish_there.recv();
            // SAFETY: this task's ArgArrayInit made an array, which is not read.
            unsafe { amiga_sys::alib::ArgArrayDone() };
        });
        made_there.recv().map_err(crate::text)?;
        let both = icon_opens();
        // SAFETY: this task's ArgArrayInit made an array, which is not read.
        unsafe { amiga_sys::alib::ArgArrayDone() };
        let mine = icon_opens();
        let _ = finish.send(());
        other.join().map_err(|_| "the ArgArrayInit thread panicked")?;
        let after = icon_opens();
        if both != before + 2 || mine != before + 1 || after != before {
            failures.push(format!("ArgArrayInit on two tasks: icon.library opens {before} before, {both} with both arrays, {mine} after this task's ArgArrayDone, {after} after the other's"));
        }
    }

    // A command run in this process, as the Shell runs one, that ends inside
    // Forbid or Disable gives them back, and one that ends inside a call that
    // changed the process's requester window or current directory puts them
    // back: the Shell goes on in the same task.
    let name = std::ffi::CString::new(program.to_str().ok_or("program name")?).map_err(crate::text)?;
    // SAFETY: the file is this program, as the linker wrote it.
    let load = || unsafe { dos.LoadSeg(&name) }.map_err(crate::text);
    // SAFETY: ExecBase is valid; the counts read are this task's.
    let nesting = || unsafe { ((*exec.as_raw()).IDNestCnt, (*exec.as_raw()).TDNestCnt) };
    // SAFETY: this task is a process, as RunCommand needs; its fields are read only.
    let fields = || unsafe { ((*me.as_ptr().cast::<t::Process>()).pr_WindowPtr, (*me.as_ptr().cast::<t::Process>()).pr_CurrentDir) };
    let (before, fields_before) = (nesting(), fields());
    // Runs the loaded program in this process with `mode` and returns its
    // result, or what it left changed in Forbid, Disable, the requester
    // window or the current directory, which is put back first. Nothing is
    // allocated on the way, so that the memory check below sees only the
    // command's.
    let run = |segments: t::BPTR, mode: &str| -> Result<i32, String> {
        const PREFIX: &[u8] = b"--novus-child-nest ";
        let mut line = [b'\n'; 64];
        line[..PREFIX.len()].copy_from_slice(PREFIX);
        line[PREFIX.len()..PREFIX.len() + mode.len()].copy_from_slice(mode.as_bytes());
        let length = PREFIX.len() + mode.len() + 1;
        // SAFETY: the segments are this program, which returns to RunCommand
        // when it ends; the line ends with a newline, as RunCommand wants.
        let result = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments, 65_536, line.as_ptr(), length as t::LONG) };
        let (after, fields_after) = (nesting(), fields());
        // What a failing command left is undone at once, so that the check
        // can report it and the Shell can go on.
        // SAFETY: each call undoes one Disable or Forbid of this task's, or
        // one Permit too many.
        unsafe {
            while nesting().0 > before.0 {
                amiga_sys::exec::Enable(exec.as_raw());
            }
            while nesting().1 > before.1 {
                amiga_sys::exec::Permit(exec.as_raw());
            }
            // One Permit too many leaves this task's next Forbid forbidding
            // nothing.
            while nesting().1 < before.1 {
                amiga_sys::exec::Forbid(exec.as_raw());
            }
        }
        if fields_after != fields_before {
            // SAFETY: this process's own fields, put back as they were before the command.
            unsafe {
                let process = me.as_ptr().cast::<t::Process>();
                (*process).pr_WindowPtr = fields_before.0;
                (*process).pr_CurrentDir = fields_before.1;
            }
        }
        if after != before || fields_after != fields_before {
            return Err(format!("{mode}: nesting {after:?} after the command, {before:?} before, code {result}; window and directory {fields_after:?} after, {fields_before:?} before"));
        }
        Ok(result)
    };
    // Loads the program again for each run, as the Shell does: UnLoadSeg
    // gives back the whole image, so the memory checks still see only the
    // command's.
    let nested = |mode: &str| -> Result<i32, String> {
        let segments = load()?;
        run(segments.as_raw(), mode)
    };
    // A loaded program starts once: its statics, such as the arguments std
    // keeps, hold the first run's values, so a second start from the same
    // segments (a Resident added with FORCE) ends at once with code 20
    // instead of running on them.
    {
        let segments = load()?;
        match (run(segments.as_raw(), "disable-exit"), run(segments.as_raw(), "disable-exit")) {
            (Ok(3), Ok(20)) => (),
            (Ok(first), Ok(second)) => failures.push(format!("two starts from one LoadSeg: codes {first} and {second}, not 3 and 20")),
            (Err(failure), _) | (_, Err(failure)) => failures.push(failure),
        }
    }
    // The requester check ends inside std's own without_requesters, which
    // std::env::temp_dir runs only when T: is there.
    if env::temp_dir() != Path::new("T:") {
        failures.push(format!("std's temp_dir is {:?}, not T:, which the requester check needs", env::temp_dir()));
    }
    for (mode, code) in [("forbid", 0), ("forbid-panic", 20), ("disable-exit", 3), ("dos-list-exit", 10), ("dos-list-thread-exit", 11), ("device-list-thread-exit", 12), ("requesters-panic", 20), ("directory-exit", 4), ("std-requesters-exit", 6), ("std-directory-exit", 6)] {
        match nested(mode) {
            Ok(result) if result != code => failures.push(format!("{mode}: the command returned {result}, not {code}")),
            Ok(_) => (),
            Err(failure) => failures.push(failure),
        }
    }

    // A command's local variables are the Shell's, so what it changes in
    // them with std::env is put back when it ends.
    let variable = |name: &CStr| {
        let mut value = [0u8; 16];
        dos.GetVar(name, &mut value, t::GVF_LOCAL_ONLY).ok().map(|length| String::from_utf8_lossy(&value[..length]).into_owned())
    };
    let _ = dos.DeleteVar(VARIABLES[0], t::GVF_LOCAL_ONLY);
    for name in &VARIABLES[1..] {
        dos.SetVar(name, b"parent", t::GVF_LOCAL_ONLY).map_err(crate::text)?;
    }
    let result = nested("std-variables");
    let seen = VARIABLES.map(variable);
    for name in VARIABLES {
        let _ = dos.DeleteVar(name, t::GVF_LOCAL_ONLY);
    }
    let parent = Some(String::from("parent"));
    match result {
        Ok(8) if seen == [None, parent.clone(), parent] => (),
        Ok(code) => failures.push(format!("std-variables: code {code}, not 8; local variables new, changed and deleted are {seen:?} after the command, not [None, Some(\"parent\"), Some(\"parent\")]")),
        Err(failure) => failures.push(failure),
    }

    // A command that ends while amiga-core's ReadArgs holds what dos.library
    // parsed frees it. The first run brings in what stays in memory; the
    // second gives back all it took.
    let free = || i64::from(exec.AvailMem(t::MEMF_ANY));
    let first = nested("args-exit");
    let before_parse = free();
    let second = nested("args-exit");
    let after_parse = free();
    match (first, second) {
        (Ok(6), Ok(6)) if after_parse + (ARGUMENT as i64) / 2 >= before_parse => (),
        (Ok(first), Ok(second)) => failures.push(format!("args-exit: codes {first} and {second}, not 6; {before_parse} bytes free before the second run, {after_parse} after")),
        (Err(failure), _) | (_, Err(failure)) => failures.push(failure),
    }

    // A command that ends while it holds std's own owners, a File open for
    // writing, a ReadDir and a Dir, gives back the handle and both locks
    // however it ends: the file can be deleted, each directory locked
    // exclusively, and the memory the file's contents took comes back.
    for (mode, code) in [("std-hold-panic", 20), ("std-hold-exit", 9), ("std-hold-alloc", 20), ("std-hold-break", 5)] {
        let path = |name: &str| std::ffi::CString::new(format!("{}{name}", held_directory(mode))).map_err(crate::text);
        let (base, directory, file) = (path("")?, path("/dir")?, path("/held")?);
        fs::create_dir_all(Path::new(directory.to_str().map_err(crate::text)?)).map_err(crate::text)?;
        // Nothing of this program's is allocated from here to `after`.
        let before = free();
        let result = nested(mode);
        let deleted = dos.DeleteFile(&file).is_ok();
        let dir_free = dos.Lock(&directory, Access::Write).is_ok();
        let base_free = dos.Lock(&base, Access::Write).is_ok();
        // Whatever is still held keeps its entry; the rest goes.
        let _ = (dos.DeleteFile(&directory), dos.DeleteFile(&base));
        let after = free();
        match result {
            Ok(result) if result == code && deleted && dir_free && base_free && after + (HELD as i64) / 2 >= before => (),
            Ok(result) => failures.push(format!("{mode}: code {result} (expected {code}); held file deleted {deleted}, ReadDir's directory free {base_free}, Dir's directory free {dir_free}; {before} bytes free before, {after} after")),
            Err(failure) => failures.push(failure),
        }
    }
    let _ = fs::remove_file("T:novus-exit");
    let _ = fs::remove_file("T:novus-exit.info");
    for index in 0..24 {
        let _ = fs::remove_file(format!("T:novus-exit-dir/f{index:02}"));
    }
    let _ = fs::remove_dir("T:novus-exit-dir");
    if let Err(failure) = drops_that_end(&program) {
        failures.push(failure);
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("; ")) }
}

/// The file the oldest state of [`ends`] deletes when it is dropped.
const WITNESS: &CStr = c"T:novus-exit-witness";
/// States in [`ends`] whose drop ends the program again: more than the
/// sixteen times the startup code once went back to the list.
const ENDS: u32 = 20;

/// A child whose forgotten states each end the program again while the end
/// of the program drops them still drops every state, the oldest last.
fn drops_that_end(program: &Path) -> Check {
    let witness = WITNESS.to_str().map_err(crate::text)?;
    fs::write(witness, b"listed").map_err(crate::text)?;
    let status = Command::new(program).arg("--novus-child-ends").status().map_err(crate::text)?;
    let kept = fs::metadata(witness).is_ok();
    let _ = fs::remove_file(witness);
    if status.code() != Some(9) {
        return Err(format!("drops that end the program: the child returned {:?}, not 9", status.code()));
    }
    if kept {
        return Err(format!("drops that end the program: the oldest of {ENDS} states was never dropped"));
    }
    Ok(())
}

/// Deletes [`WITNESS`] when dropped, through a dos.library open of its own.
struct Witness(*mut t::Library);

impl Drop for Witness {
    fn drop(&mut self) {
        // SAFETY: the open is this value's, closed once after the call; the
        // name is NUL-terminated.
        unsafe {
            amiga_sys::dos::DeleteFile(self.0.cast(), WITNESS.as_ptr().cast());
            amiga_sys::exec::CloseLibrary(amiga_sys::exec_base(), self.0);
        }
    }
}

/// Ends the program again when dropped, as `process::exit` in a `Drop` does.
struct Ends;

impl Drop for Ends {
    fn drop(&mut self) {
        std::process::exit(9);
    }
}

/// The child of [`drops_that_end`]: lists a [`Witness`], then [`ENDS`]
/// states that end the program, forgets them all and returns.
pub fn ends() {
    // SAFETY: ExecBase is valid and the name NUL-terminated.
    let dos = unsafe { amiga_sys::exec::OpenLibrary(amiga_sys::exec_base(), c"dos.library".as_ptr().cast(), 37) };
    if dos.is_null() {
        std::process::exit(30);
    }
    let Ok(witness) = amiga_sys::exit::Tracked::new(Witness(dos)) else { std::process::exit(31) };
    std::mem::forget(witness);
    for _ in 0..ENDS {
        let Ok(end) = amiga_sys::exit::Tracked::new(Ends) else { std::process::exit(32) };
        std::mem::forget(end);
    }
}

/// Makes `count` owners from `handle`, a second handle of a library, with
/// `forget`, which forgets each. Until the handle is dropped they hold at
/// least the memory of their tracking nodes; dropping it gives that back,
/// which it does only after each owner's resource has been released.
pub fn forgotten<H>(what: &str, handle: H, count: u32, mut forget: impl FnMut(&H) -> bool) -> Check {
    // A tracking node is a link of more than 24 bytes and the state, which
    // AllocMem rounds up to a multiple of eight: at least 32 bytes.
    let least = i64::from(count) * 32;
    // SAFETY: AvailMem takes any requirements.
    let free = || i64::from(unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) });
    // With no spare nodes to take, each state forgotten takes new memory.
    amiga_sys::exit::release_spares();
    let before = free();
    for made in 0..count {
        if !forget(&handle) {
            return Err(format!("{what}: number {made} of {count} was not made"));
        }
    }
    let held = free();
    drop(handle);
    let after = free();
    // Other tasks allocate and free meanwhile: most of it must come back.
    if before - held < least || before - after > least / 2 {
        return Err(format!("{what}: {before} bytes free, {held} with {count} forgotten, {after} once their handle was dropped"));
    }
    Ok(())
}

/// `--novus-child-nest MODE`: run by `RunCommand` in the checking program's
/// own process, ends inside Forbid or Disable, or inside a call that changed
/// the process's requester window or current directory, as MODE says.
pub fn nest(mode: &str) {
    let (Ok(exec), Ok(dos)) = (Exec::open(37), Dos::open(37)) else { std::process::exit(30) };
    match mode {
        "requesters-panic" => amiga_sys::dos::without_requesters(|| panic!("deliberate panic without requesters")),
        "directory-exit" => {
            let Ok(directory) = dos.Lock(DIRECTORY, Access::Read) else { std::process::exit(32) };
            let _ = dos.CurrentDir(&directory, || std::process::exit(4));
        }
        "forbid" => std::mem::forget(exec.Forbid()),
        // dos.library's LockDosList also forbids, and UnLockDosList permits:
        // the lock held at the end is given back with its own Forbid.
        "dos-list-exit" => {
            let Some(_list) = dos.LockDosList(VOLUMES | t::LDF_READ) else { std::process::exit(57) };
            std::process::exit(10);
        }
        // A lock still held when the thread that took it has ended is given
        // back at exit by the main task: UnLockDosList's Permit must not
        // lower that task's count.
        "dos-list-thread-exit" => {
            let held = std::thread::spawn(|| {
                let Ok(dos) = Dos::open(37) else { return false };
                let Some(list) = dos.LockDosList(VOLUMES | t::LDF_READ) else { return false };
                std::mem::forget(list);
                std::mem::forget(dos);
                true
            });
            if !matches!(held.join(), Ok(true)) {
                std::process::exit(58);
            }
            std::process::exit(11);
        }
        // The same through amiga-core's walk of the device list.
        "device-list-thread-exit" => {
            let held = std::thread::spawn(|| {
                let Some(dos) = amiga_core::Dos::open(37) else { return false };
                let Some(devices) = dos.lock_devices() else { return false };
                std::mem::forget(devices);
                std::mem::forget(dos);
                true
            });
            if !matches!(held.join(), Ok(true)) {
                std::process::exit(59);
            }
            std::process::exit(12);
        }
        "forbid-panic" => {
            let _forbidden = exec.Forbid();
            panic!("deliberate panic inside Forbid");
        }
        "disable-exit" => {
            // SAFETY: a check of the way out: the program ends at once, and
            // nothing here waits for an interrupt.
            let _disabled = unsafe { exec.Disable() };
            std::process::exit(3);
        }
        // Ends at the first allocation inside std's without_requesters,
        // where std::env::temp_dir looks at T:.
        "std-requesters-exit" => {
            arm(0, 6);
            let _ = env::temp_dir();
            std::process::exit(33);
        }
        // Ends at the first allocation inside a std::fs::Dir call, which runs
        // with a lock on the directory as the process's current one.
        "std-directory-exit" => {
            let Ok(directory) = fs::Dir::open("RAM:") else { std::process::exit(34) };
            arm(0, 6);
            let _ = directory.metadata("novus-no-such-file");
            std::process::exit(33);
        }
        "std-variables" => {
            // SAFETY: no other thread reads or changes the environment.
            unsafe {
                env::set_var("NOVUS_EXIT_NEW", "child");
                env::set_var("NOVUS_EXIT_CHANGED", "child");
                env::remove_var("NOVUS_EXIT_DELETED");
            }
            std::process::exit(8);
        }
        // Ends while amiga-core's ReadArgs copies out the long argument,
        // with the arguments dos.library parsed still held.
        "args-exit" => {
            let line = "x".repeat(ARGUMENT);
            arm(ARGUMENT, 6);
            let _ = Line::parse_args(&line);
            std::process::exit(33);
        }
        mode if mode.starts_with("std-hold-") => hold_std(&exec, mode),
        _ => std::process::exit(31),
    }
}

/// The bytes the held file is written with: enough that keeping them
/// shows in AvailMem.
const HELD: usize = 16 * 1024;

/// The directory, with a `dir` inside, in which a `std-hold-` command holds
/// std's owners.
fn held_directory(mode: &str) -> String {
    format!("RAM:novus-{mode}")
}

/// `std-hold-HOW`: holds a File open for writing, a ReadDir and a Dir, and
/// ends while it holds them as HOW says.
fn hold_std(exec: &Exec, mode: &str) -> ! {
    let base = held_directory(mode);
    let Ok(mut file) = fs::File::create(format!("{base}/held")) else { std::process::exit(50) };
    if file.write_all(&vec![0x55; HELD]).is_err() {
        std::process::exit(51);
    }
    let Ok(_entries) = fs::read_dir(&base) else { std::process::exit(52) };
    let Ok(_directory) = fs::Dir::open(format!("{base}/dir")) else { std::process::exit(53) };
    match mode {
        "std-hold-panic" => panic!("deliberate panic holding std's owners"),
        "std-hold-exit" => std::process::exit(9),
        "std-hold-alloc" => {
            arm(0, FAIL);
            std::hint::black_box(Vec::<u8>::with_capacity(64));
            std::process::exit(54)
        }
        "std-hold-break" => {
            // The user's Ctrl-C, which std sees at its next sleep.
            exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
            thread::sleep(Duration::from_millis(20));
            std::process::exit(55)
        }
        _ => std::process::exit(56),
    }
}

/// The broker the child holds; `port` for the commands it hears.
fn new_broker(port: Option<amiga_sys::exec::MsgPort<'_>>) -> NewBroker<'static, '_> {
    NewBroker { nb_Name: BROKER, nb_Title: c"novus exit check", nb_Descr: c"held until the child ends", nb_Unique: t::NBU_UNIQUE as i16, nb_Flags: 0, nb_Pri: 0, nb_Port: port }
}

/// `--novus-child-hold MODE`: takes hold, takes a command and holds it
/// unanswered, waits for Ctrl-D (or Ctrl-C with `break`), then ends as MODE
/// says.
pub fn hold(mode: &str) {
    let (Ok(exec), Ok(dos), Ok(rexx), Ok(iff), Ok(cx)) = (Exec::open(37), Dos::open(37), Rexxsyslib::open(36), Iffparse::open(36), Commodities::open(37)) else {
        std::process::exit(30);
    };
    let Ok(lock) = dos.Lock(FILE, Access::Read) else { std::process::exit(31) };
    // A search and a scan each hold a lock on the directory; the scan is
    // left after its first call, which dos.library 40 to 46 does not make.
    // All before the DOS list is locked, as these wait for a handler, and
    // before the port tells the parent that everything is held.
    let Ok(directory) = dos.Lock(DIRECTORY, Access::Read) else { std::process::exit(38) };
    let scan = if (40..47).contains(&dos.version()) {
        None
    } else {
        let Ok(mut scan) = ExAllControl::new(&dos, &directory, 512, ExAllType::Comment, None) else { std::process::exit(39) };
        if !matches!(dos.ExAll(&mut scan), Ok(Some(_))) {
            std::process::exit(40);
        }
        Some(scan)
    };
    let Ok(search) = dos.MatchFirst(c"T:novus-exit-dir/#?", 64, 0, 0) else { std::process::exit(41) };
    let Ok(notify) = dos.StartNotify(FILE, NotifyBy::Signal, 0, 0) else { std::process::exit(42) };
    // Two tool type arrays, as Workbench programs make them, with no
    // ArgArrayDone. Without icon.library or its icon, neither is made.
    let mut argument = t::WBArg { wa_Lock: t::BPTR::NULL, wa_Name: FILE.as_ptr().cast_mut().cast() };
    // SAFETY: a WBStartup of zeros is valid, and ArgArrayInit reads only
    // the one argument, which outlives both calls; neither array is read.
    unsafe {
        let mut startup: t::WBStartup = core::mem::zeroed();
        startup.sm_NumArgs = 1;
        startup.sm_ArgList = &mut argument;
        amiga_sys::alib::ArgArrayInit(0, (&raw mut startup).cast());
        amiga_sys::alib::ArgArrayInit(0, (&raw mut startup).cast());
    }
    let Some(core_dos) = amiga_core::Dos::open(37) else { std::process::exit(43) };
    let Some(file) = core_dos.open_read(FILE) else { std::process::exit(44) };
    let Some(library) = amiga_core::Library::open(c"iffparse.library", 36) else { std::process::exit(45) };
    let Some(device) = amiga_core::IoDevice::open(c"timer.device", t::UNIT_VBLANK) else { std::process::exit(46) };
    // The first misc.resource unit free, if any, taken before the public
    // port shows the checker that all is held. The resource keeps a pointer
    // to the name, which is in this program.
    let misc = Misc::open().ok();
    let unit = misc.as_ref().and_then(|misc| UNITS.into_iter().find_map(|unit| misc.AllocMiscResource(unit, c"novus-exit-child").ok()));
    let Some(message_port) = exec.CreateMsgPort() else { std::process::exit(32) };
    let Ok(port) = Port::new(&rexx, message_port, Some(PORT)) else { std::process::exit(33) };
    let Some(list) = dos.LockDosList(VOLUMES | t::LDF_READ) else { std::process::exit(34) };
    let Some(devices) = core_dos.lock_devices() else { std::process::exit(47) };
    // An hour's wait, in progress while the child ends.
    let Some(request) = exec.CreateMsgPort().and_then(|reply| exec.CreateIORequest(reply)) else { std::process::exit(35) };
    let Ok(mut timer) = exec.OpenDevice(TimerUnit::VBlank, request) else { std::process::exit(36) };
    if !exec.SendIO(&mut timer, TimerCommand::AddRequest(t::timeval { tv_secs: 3600, tv_micro: 0 })) {
        std::process::exit(37);
    }
    let Ok(broker) = cx.CxBroker(new_broker(exec.CreateMsgPort())) else { std::process::exit(48) };
    // The parent's command, held unanswered until the child ends.
    let mut command = None;
    loop {
        if command.is_none() {
            if let Some(Arrived::Command(arrived)) = port.GetMsg() {
                command = Some(arrived);
            }
        }
        if mode == "break" {
            // std ends the program with code 5 when a sleep sees Ctrl-C.
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        // SAFETY: Wait takes any signal mask.
        if unsafe { amiga_sys::exec::Wait(amiga_sys::exec_base(), t::SIGBREAKF_CTRL_D | port.signal_mask()) } & t::SIGBREAKF_CTRL_D != 0 {
            break;
        }
    }
    if command.is_none() {
        std::process::exit(49);
    }
    match mode {
        "panic" => panic!("deliberate panic while holding"),
        "exit" => std::process::exit(7),
        _ => {
            // Each before what it borrows.
            std::mem::forget(devices);
            std::mem::forget(device);
            std::mem::forget(library);
            std::mem::forget(file);
            std::mem::forget(core_dos);
            std::mem::forget(notify);
            std::mem::forget(search);
            std::mem::forget(scan);
            std::mem::forget(directory);
            std::mem::forget(unit);
            std::mem::forget(misc);
            std::mem::forget(command);
            std::mem::forget(broker);
            std::mem::forget(cx);
            std::mem::forget(timer);
            std::mem::forget(list);
            std::mem::forget(port);
            std::mem::forget(lock);
            std::mem::forget(iff);
            std::mem::forget(rexx);
            std::mem::forget(dos);
            std::mem::forget(exec);
        }
    }
}
