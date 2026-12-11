//! What a program holds is given back however it ends: when it panics,
//! calls `process::exit`, is broken with Ctrl-C, or forgets its owners and
//! returns; and a forgotten owner is given back when what it was made from is
//! dropped.

use crate::Check;
use amiga_sys::dos::Access;
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::rexxsyslib::Port;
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

    // A child holding a shared lock, a public port, a library open and the
    // DOS list gives each back however it ends.
    let iff = Iffparse::open(36).map_err(crate::text)?;
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let opens = || unsafe { (*iff.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let baseline = opens();
    let list_free = || dos.AttemptLockDosList(VOLUMES | t::LDF_WRITE).is_some();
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
        ensure!(!exclusive() && opens() == baseline + 1 && !list_free());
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
        if !exclusive() || opens() != baseline || !list_free() {
            return Err(format!("{mode}: lock {}, opens {} of {baseline}, list {}", !exclusive(), opens(), !list_free()));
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
    let Some(message_port) = exec.CreateMsgPort() else { std::process::exit(32) };
    let Ok(port) = Port::new(&rexx, message_port, Some(PORT)) else { std::process::exit(33) };
    let Some(list) = dos.LockDosList(VOLUMES | t::LDF_READ) else { std::process::exit(34) };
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
