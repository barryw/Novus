//! What a program holds is given back however it ends: when it panics,
//! calls `process::exit`, is broken with Ctrl-C, or forgets its owners and
//! returns; and a forgotten owner is given back when what it was made from is
//! dropped.

use crate::Check;
use amiga_sys::dos::{Access, ExAllControl, ExAllType, NotifyBy};
use amiga_sys::types as t;
use amiga_sys::misc::Unit;
use amiga_sys::{Dos, Exec, Icon, Iffparse, Misc, Rexxsyslib};
use amiga_sys::rexxsyslib::Port;
use amiga_sys::timer::{Command as TimerCommand, Unit as TimerUnit};
use std::ffi::CStr;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const FILE: &CStr = c"T:novus-exit";
/// A directory the child searches and scans, with more entries than one
/// small `ExAll` call takes.
const DIRECTORY: &CStr = c"T:novus-exit-dir";
const PORT: &CStr = c"NOVUS-EXIT";
/// The misc.resource units the child may take, the least used first.
const UNITS: [Unit; 4] = [Unit::ParallelBits, Unit::SerialBits, Unit::ParallelPort, Unit::SerialPort];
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
    // list, a timer request in progress, a search and a scan of a directory,
    // a notification, and two tool type arrays gives each back however it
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
        // Everything is held before the child ends.
        if exclusive() || opens() != baseline + 2 || list_free() || timer_opens() < timers + 2 || directory_free() || icon_opens() != icon_baseline + arrays {
            let _ = child.kill();
            return Err(format!("{mode}: while held: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}, directory locked {}, icon.library opens {} of {icon_baseline}", !exclusive(), opens(), !list_free(), timer_opens(), !directory_free(), icon_opens()));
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
        if !exclusive() || opens() != baseline || !list_free() || timer_opens() != timers || !directory_free() || icon_opens() != icon_baseline || units_free() != units.len() {
            return Err(format!("{mode}: lock {}, opens {} of {baseline}, list {}, timer opens {} of {timers}, directory locked {}, icon.library opens {} of {icon_baseline}, misc units free {} of {}", !exclusive(), opens(), !list_free(), timer_opens(), !directory_free(), icon_opens(), units_free(), units.len()));
        }
        // A change the child's notification would have been told of: the
        // filing system would signal a task that is gone had it not been ended.
        fs::write("T:novus-exit", b"changed").map_err(crate::text)?;
    }

    // A command run in this process, as the Shell runs one, that ends inside
    // Forbid or Disable gives them back, and one that ends inside a call that
    // changed the process's requester window or current directory puts them
    // back: the Shell goes on in the same task.
    let name = std::ffi::CString::new(program.to_str().ok_or("program name")?).map_err(crate::text)?;
    // SAFETY: the file is this program, as the linker wrote it.
    let segments = unsafe { dos.LoadSeg(&name) }.map_err(crate::text)?;
    // SAFETY: ExecBase is valid; the counts read are this task's.
    let nesting = || unsafe { ((*exec.as_raw()).IDNestCnt, (*exec.as_raw()).TDNestCnt) };
    // SAFETY: this task is a process, as RunCommand needs; its fields are read only.
    let fields = || unsafe { ((*me.as_ptr().cast::<t::Process>()).pr_WindowPtr, (*me.as_ptr().cast::<t::Process>()).pr_CurrentDir) };
    let (before, fields_before) = (nesting(), fields());
    for (mode, code) in [("forbid", 0), ("forbid-panic", 20), ("disable-exit", 3), ("requesters-panic", 20), ("directory-exit", 4)] {
        let line = format!("--novus-child-nest {mode}\n");
        // SAFETY: the segments are this program, which returns to RunCommand
        // when it ends; the line ends with a newline, as RunCommand wants.
        let result = unsafe { amiga_sys::dos::RunCommand(dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as t::LONG) };
        let (after, fields_after) = (nesting(), fields());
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
        // SAFETY: this process's own fields, put back as they were before the command.
        unsafe {
            let process = me.as_ptr().cast::<t::Process>();
            (*process).pr_WindowPtr = fields_before.0;
            (*process).pr_CurrentDir = fields_before.1;
        }
        if after != before || result != code || fields_after != fields_before {
            return Err(format!("{mode}: nesting {after:?} after the command, {before:?} before, code {result}; window and directory {fields_after:?} after, {fields_before:?} before"));
        }
    }
    drop(segments);
    let _ = fs::remove_file("T:novus-exit");
    let _ = fs::remove_file("T:novus-exit.info");
    for index in 0..24 {
        let _ = fs::remove_file(format!("T:novus-exit-dir/f{index:02}"));
    }
    let _ = fs::remove_dir("T:novus-exit-dir");
    Ok(())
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
            std::mem::forget(notify);
            std::mem::forget(search);
            std::mem::forget(scan);
            std::mem::forget(directory);
            std::mem::forget(unit);
            std::mem::forget(misc);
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
