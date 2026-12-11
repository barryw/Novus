//! What a program holds is given back however it ends: when it panics,
//! calls `process::exit`, is broken with Ctrl-C, or forgets its owners and
//! returns; and a forgotten owner is given back when what it was made from is
//! dropped.

use crate::Check;
use amiga_sys::dos::Access;
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::rexxsyslib::Port;
use amiga_sys::timer::{Command as TimerCommand, Unit as TimerUnit};
use std::ffi::CStr;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const FILE: &CStr = c"T:novus-exit";
const PORT: &CStr = c"NOVUS-EXIT";
/// The volumes in the DOS list, locked for reading by the child.
const VOLUMES: u32 = t::LDF_VOLUMES;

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
    // list and a timer request in progress gives each back however it ends,
    // through amiga-sys and through amiga-core's own owners.
    let iff = Iffparse::open(36).map_err(crate::text)?;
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
        // Everything is held before the child ends.
        if exclusive() || opens() != baseline + 2 || list_free() || timer_opens() < timers + 2 {
            return Err(format!("{mode} held: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}", !exclusive(), opens(), !list_free(), timer_opens()));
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
        if !exclusive() || opens() != baseline || !list_free() || timer_opens() != timers {
            return Err(format!("{mode}: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}", !exclusive(), opens(), !list_free(), timer_opens()));
        }
    }

    // A command run in this process, as the Shell runs one, that ends inside
    // Forbid or Disable gives them back: the Shell goes on in the same task.
    let name = std::ffi::CString::new(program.to_str().ok_or("program name")?).map_err(crate::text)?;
    // SAFETY: the file is this program, as the linker wrote it.
    let segments = unsafe { dos.LoadSeg(&name) }.map_err(crate::text)?;
    // SAFETY: ExecBase is valid; the counts read are this task's.
    let nesting = || unsafe { ((*exec.as_raw()).IDNestCnt, (*exec.as_raw()).TDNestCnt) };
    let before = nesting();
    for (mode, code) in [("forbid", 0), ("forbid-panic", 20), ("disable-exit", 3)] {
        let line = format!("--novus-child-nest {mode}\n");
        // SAFETY: the segments are this program, which returns to RunCommand
        // when it ends; the line ends with a newline, as RunCommand wants.
        let result = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as t::LONG) };
        let after = nesting();
        // What the command left is undone at once, so the check can report it.
        // SAFETY: each call undoes one Disable or Forbid of this task's.
        unsafe {
            while nesting().0 > before.0 {
                amiga_sys::exec::Enable(exec.as_raw());
            }
            while nesting().1 > before.1 {
                amiga_sys::exec::Permit(exec.as_raw());
            }
        }
        if after != before || result != code {
            return Err(format!("{mode}: nesting {after:?} after the command, {before:?} before, code {result}"));
        }
    }
    drop(segments);
    let _ = fs::remove_file("T:novus-exit");
    Ok(())
}

/// `--novus-child-nest MODE`: run by `RunCommand` in the checking program's
/// own process, ends inside Forbid or Disable as MODE says.
pub fn nest(mode: &str) {
    let Ok(exec) = Exec::open(37) else { std::process::exit(30) };
    match mode {
        "forbid" => std::mem::forget(exec.Forbid()),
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
        _ => std::process::exit(31),
    }
}

/// `--novus-child-hold MODE`: takes hold, waits for Ctrl-D (or Ctrl-C with
/// `break`), then ends as MODE says.
pub fn hold(mode: &str) {
    let (Ok(exec), Ok(dos), Ok(rexx), Ok(iff)) = (Exec::open(37), Dos::open(37), Rexxsyslib::open(36), Iffparse::open(36)) else {
        std::process::exit(30);
    };
    let Ok(lock) = dos.Lock(FILE, Access::Read) else { std::process::exit(31) };
    let Some(core_dos) = amiga_core::Dos::open(37) else { std::process::exit(38) };
    let Some(file) = core_dos.open_read(FILE) else { std::process::exit(39) };
    let Some(library) = amiga_core::Library::open(c"iffparse.library", 36) else { std::process::exit(40) };
    let Some(device) = amiga_core::IoDevice::open(c"timer.device", t::UNIT_VBLANK) else { std::process::exit(41) };
    let Some(message_port) = exec.CreateMsgPort() else { std::process::exit(32) };
    let Ok(port) = Port::new(&rexx, message_port, Some(PORT)) else { std::process::exit(33) };
    let Some(list) = dos.LockDosList(VOLUMES | t::LDF_READ) else { std::process::exit(34) };
    let Some(devices) = core_dos.lock_devices() else { std::process::exit(42) };
    // An hour's wait, in progress while the child ends.
    let Some(request) = exec.CreateMsgPort().and_then(|reply| exec.CreateIORequest(reply)) else { std::process::exit(35) };
    let Ok(mut timer) = exec.OpenDevice(TimerUnit::VBlank, request) else { std::process::exit(36) };
    if !exec.SendIO(&mut timer, TimerCommand::AddRequest(t::timeval { tv_secs: 3600, tv_micro: 0 })) {
        std::process::exit(37);
    }
    if mode == "break" {
        // std ends the program with code 5 when a sleep sees Ctrl-C.
        loop {
            thread::sleep(Duration::from_millis(50));
        }
    }
    // SAFETY: Wait takes any signal mask.
    unsafe { amiga_sys::exec::Wait(amiga_sys::exec_base(), t::SIGBREAKF_CTRL_D) };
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
