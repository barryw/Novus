#![feature(asm_experimental_arch)]
//! Exercises the `#[amiga_device]` runtime through DEVS:device-async-smoke.device
//! and DEVS:device-macro-smoke.device: concurrent queued I/O on two units,
//! STOP/AbortIO/START, FLUSH, RESET, quick I/O, NSCMD_DEVICEQUERY, payload
//! checks, unit open counts, exclusive units, fresh unit state, expunge, and
//! memory after expunge. Then the last close of a unit whose task is inside a
//! handler, and handlers that panic on the unit task and inside BeginIO.
//! Prints PASS or FAIL lines.

mod storage_dma;
mod trackdisk_change;

use amiga_sys::{exec, exec_base, types as t};
use core::ffi::CStr;
use core::mem::size_of;
use core::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

const ASYNC: &CStr = c"device-async-smoke.device";
const EXCLUSIVE: &CStr = c"device-macro-smoke.device";
const MANY: usize = 32;
const SIZE: u16 = 20;
const WRITES: u16 = 21;
/// Holds the unit task until RELEASE, or for io_Offset rounds.
const HOLD: u16 = 22;
/// Panics on the unit task.
const FAIL: u16 = 23;
/// Panics inside BeginIO; quick.
const FAIL_QUICK: u16 = 24;
/// Ends a HOLD; quick.
const RELEASE: u16 = 25;
const ABORTED: i8 = t::IOERR_ABORTED as i8;

static FAILURES: AtomicU32 = AtomicU32::new(0);

macro_rules! check {
    ($condition:expr, $($what:tt)*) => {
        if !$condition {
            FAILURES.fetch_add(1, Relaxed);
            println!("FAIL {}", format!($($what)*));
        }
    };
}

type Io = *mut t::IOStdReq;

fn new_request(port: *mut t::MsgPort) -> Io {
    // SAFETY: a fresh IOStdReq on a live port; freed by `delete`.
    let io = unsafe { exec::CreateIORequest(exec_base(), port, size_of::<t::IOStdReq>() as u32) }.cast::<t::IOStdReq>();
    assert!(!io.is_null(), "CreateIORequest");
    io
}

fn delete(io: Io) {
    // SAFETY: `io` came from `new_request` and is not in use.
    unsafe { exec::DeleteIORequest(exec_base(), io.cast()) }
}

static RAM_DEVICES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn open(name: &CStr, unit: u32, port: *mut t::MsgPort) -> Result<Io, i8> {
    let name = if RAM_DEVICES.load(Relaxed) && !loaded(name) {
        if name == ASYNC { c"RAM:OU21/device-async-smoke.device" }
        else if name == EXCLUSIVE { c"RAM:OU21/device-macro-smoke.device" }
        else { name }
    } else { name };
    let io = new_request(port);
    // SAFETY: a fresh request; the name is NUL-terminated.
    match unsafe { exec::OpenDevice(exec_base(), name.as_ptr().cast(), unit, io.cast(), 0) } {
        0 => Ok(io),
        error => {
            delete(io);
            Err(error)
        }
    }
}

fn close(io: Io) {
    // SAFETY: `io` is open and idle.
    unsafe { exec::CloseDevice(exec_base(), io.cast()) };
    delete(io);
}

/// A second request on the same open unit, as Exec devices allow.
fn copy(io: Io, port: *mut t::MsgPort) -> Io {
    let copy = new_request(port);
    // SAFETY: both requests are live; only the device and unit are copied.
    unsafe {
        (*copy).io_Device = (*io).io_Device;
        (*copy).io_Unit = (*io).io_Unit;
    }
    copy
}

fn set(io: Io, command: u16, data: *mut u8, length: u32, offset: u32) {
    // SAFETY: `io` is live and idle.
    unsafe {
        (*io).io_Command = command;
        (*io).io_Flags = 0;
        (*io).io_Error = 0;
        (*io).io_Data = data.cast();
        (*io).io_Length = length;
        (*io).io_Offset = offset;
        (*io).io_Actual = 0;
    }
}

fn result(io: Io) -> (i8, u32) {
    // SAFETY: `io` is live and complete.
    unsafe { ((*io).io_Error, (*io).io_Actual) }
}

fn do_io(io: Io, command: u16, data: *mut u8, length: u32, offset: u32) -> (i8, u32) {
    set(io, command, data, length, offset);
    // SAFETY: `io` is open; `data` covers `length` bytes for the command.
    unsafe { exec::DoIO(exec_base(), io.cast()) };
    result(io)
}

fn send(io: Io, command: u16, data: *mut u8, length: u32, offset: u32) {
    set(io, command, data, length, offset);
    // SAFETY: as in `do_io`; the caller waits before reusing `io` or `data`.
    unsafe { exec::SendIO(exec_base(), io.cast()) };
}

fn wait(io: Io) -> (i8, u32) {
    // SAFETY: `io` was sent.
    unsafe { exec::WaitIO(exec_base(), io.cast()) };
    result(io)
}

fn done(io: Io) -> bool {
    // SAFETY: `io` is live.
    !unsafe { exec::CheckIO(exec_base(), io.cast()) }.is_null()
}

/// `BeginIO` with `IOF_QUICK`, as a caller that can take inline completion.
/// Returns whether the request completed inline (`IOF_QUICK` still set).
fn begin_quick(io: Io, command: u16) -> bool {
    set(io, command, null_mut(), 0, 0);
    // SAFETY: `io` is open; the device's BeginIO vector is at -30 of io_Device.
    unsafe {
        (*io).io_Flags = t::IOF_QUICK as u8;
        core::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l (20, %a1), %a6",
            "jsr (-30, %a6)",
            "move.l (%sp)+, %a6",
            inout("a1") io => _,
            lateout("d0") _,
            lateout("d1") _,
            lateout("a0") _,
        );
        (*io).io_Flags & t::IOF_QUICK as u8 != 0
    }
}

fn unit_opens(io: Io) -> u16 {
    // SAFETY: `io` is open, so io_Unit is the device's live unit.
    unsafe { (*(*io).io_Unit).unit_OpenCnt }
}

fn device_opens(io: Io) -> u16 {
    // SAFETY: `io` is open, so io_Device is live.
    unsafe { (*(*io).io_Device).dd_Library.lib_OpenCnt }
}

fn loaded(name: &CStr) -> bool {
    // SAFETY: the device list is read under Forbid.
    unsafe {
        exec::Forbid(exec_base());
        let found = exec::FindName(exec_base(), &raw mut (*exec_base()).DeviceList, name.as_ptr().cast());
        exec::Permit(exec_base());
        !found.is_null()
    }
}

/// A request Exec cannot satisfy makes it expunge every unused device.
fn flush() -> u32 {
    // Other tasks can refill reclaimable caches as soon as AllocMem returns.
    // Sample the same post-expunge state on both sides of the exercise.
    let (memory, free) = unsafe {
        let base = exec_base();
        exec::Forbid(base);
        let memory = exec::AllocMem(base, 0x7fff_fff0, t::MEMF_PUBLIC);
        if !memory.is_null() { exec::FreeMem(base, memory, 0x7fff_fff0); }
        let free = exec::AvailMem(base, t::MEMF_ANY);
        exec::Permit(base);
        (memory, free)
    };
    assert!(memory.is_null(), "memory pressure did not expunge residents");
    free
}

fn read_unit(io: Io) -> [u8; 256] {
    let mut bytes = [0xEE; 256];
    let (error, actual) = do_io(io, t::CMD_READ as u16, bytes.as_mut_ptr(), 256, 0);
    check!(error == 0 && actual == 256, "read unit: error {error}, actual {actual}");
    bytes
}

fn query(io: Io) {
    let mut result: t::NSDeviceQueryResult = unsafe { core::mem::zeroed() };
    let length = size_of::<t::NSDeviceQueryResult>() as u32;
    let (error, actual) = do_io(io, t::NSCMD_DEVICEQUERY as u16, (&raw mut result).cast(), length, 0);
    check!(error == 0 && actual == length, "device query: error {error}, actual {actual}");
    check!(result.nsdqr_SizeAvailable == length && result.nsdqr_DeviceType == 14,
           "device query fields: size {}, type {}", result.nsdqr_SizeAvailable, result.nsdqr_DeviceType);
    let mut commands = Vec::new();
    let mut next = result.nsdqr_SupportedCommands.cast::<u16>();
    // SAFETY: the device returns a zero-terminated command list.
    unsafe {
        while !next.is_null() && *next != 0 && commands.len() < 64 {
            commands.push(*next);
            next = next.add(1);
        }
    }
    check!(commands == [1, 2, 3, 4, 5, 6, 7, 8, 20, 21, 22, 23, 24, 25, 26, 27, 28, 0x4000], "supported commands {commands:x?}");
}

/// Test the named semaphore using the same Exec API as the native driver.
fn bus_available() -> bool {
    unsafe {
        let base = exec_base();
        exec::Forbid(base);
        let semaphore = exec::FindSemaphore(base, c"NanoMig SD DMA v1".as_ptr().cast());
        let available = !semaphore.is_null() && exec::AttemptSemaphore(base, semaphore) != 0;
        if available { exec::ReleaseSemaphore(base, semaphore); }
        exec::Permit(base);
        available
    }
}

fn exercise(port: *mut t::MsgPort, quiet: bool) {
    let unit0 = match open(ASYNC, 0, port) {
        Ok(io) => io,
        Err(error) => {
            check!(false, "open unit 0: {error}");
            return;
        }
    };
    let unit1 = open(ASYNC, 1, port).expect("open unit 1");
    check!(open(ASYNC, 4, port) == Err(t::IOERR_OPENFAIL as i8), "unit 4 is out of range");
    for _ in 0..16 {
        let before = device_opens(unit0);
        match open(ASYNC, 2, port) {
            Err(error) => check!(error == t::IOERR_OPENFAIL as i8, "absent unit error: {error}"),
            Ok(io) => { close(io); check!(false, "absent unit unexpectedly opened"); }
        }
        check!(device_opens(unit0) == before, "rejected open changed device count");
        check!(do_io(unit0, 26, null_mut(), 0, 1).0 == 0, "make unit available");
        let first = open(ASYNC, 2, port).expect("retry after rejection");
        check!(do_io(unit0, 26, null_mut(), 0, 0).0 == 0, "clear hardware condition");
        let second = open(ASYNC, 2, port).expect("reuse initialized unit");
        check!(do_io(second, WRITES, null_mut(), 0, 0) == (0, 2), "constructor received unit number");
        check!(unit_opens(first) == 2, "second opener shares the unit");
        close(second);
        close(first);
        check!(device_opens(unit0) == before, "accepted and closed opens balance");
    }
    check!(device_opens(unit0) == 2 && unit_opens(unit0) == 1 && unit_opens(unit1) == 1,
           "open counts: device {}, units {} {}", device_opens(unit0), unit_opens(unit0), unit_opens(unit1));
    query(unit0);
    check!(do_io(unit0, 27, null_mut(), 0, 0) == (0, 27), "queued SD semaphore claim");
    check!(bus_available(), "native caller can obtain SD semaphore after callback");
    check!(begin_quick(unit0, 28) && result(unit0) == (0, 28), "inline claim refused");

    // Quick I/O on an idle unit completes inside BeginIO.
    check!(begin_quick(unit0, SIZE) && result(unit0) == (0, 256), "quick size inline: {:?}", result(unit0));
    check!(do_io(unit0, 99, null_mut(), 0, 0).0 == t::IOERR_NOCMD as i8, "unknown command");

    // Many concurrent writes, each queued for the unit task.
    let requests: Vec<Io> = (0..MANY).map(|_| copy(unit0, port)).collect();
    let mut sources = [[0u8; 8]; MANY];
    for (index, (io, source)) in requests.iter().zip(sources.iter_mut()).enumerate() {
        *source = [index as u8 + 1; 8];
        send(*io, t::CMD_WRITE as u16, source.as_mut_ptr(), 8, index as u32 * 8);
    }
    for (index, io) in requests.iter().enumerate() {
        let (error, actual) = wait(*io);
        check!(error == 0 && actual == 8, "concurrent write {index}: error {error}, actual {actual}");
    }
    let bytes = read_unit(unit0);
    check!((0..MANY).all(|index| bytes[index * 8..index * 8 + 8] == [index as u8 + 1; 8]), "concurrent data");
    check!(do_io(unit0, WRITES, null_mut(), 0, 0) == (0, MANY as u32), "write count");
    check!(read_unit(unit1) == [0; 256], "unit 1 has its own state");

    // STOP holds the queue; AbortIO takes requests out of it; START runs the rest.
    check!(do_io(unit0, t::CMD_STOP as u16, null_mut(), 0, 0).0 == 0, "stop");
    let mut patterns = [[0u8; 8]; 8];
    for (index, pattern) in patterns.iter_mut().enumerate() {
        *pattern = [0xA0 + index as u8; 8];
        send(requests[index], t::CMD_WRITE as u16, pattern.as_mut_ptr(), 8, index as u32 * 8);
    }
    let quick = requests[8];
    check!(!begin_quick(quick, SIZE), "quick request queues while stopped");
    check!(requests[..9].iter().all(|io| !done(*io)), "stopped unit holds its queue");
    for index in [1, 3, 5] {
        // SAFETY: the request is queued.
        unsafe { exec::AbortIO(exec_base(), requests[index].cast()) };
    }
    check!(do_io(unit0, t::CMD_START as u16, null_mut(), 0, 0).0 == 0, "start");
    for (index, io) in requests[..8].iter().enumerate() {
        let want = if index % 2 == 1 && index < 6 { t::IOERR_ABORTED as i8 } else { 0 };
        let (error, _) = wait(*io);
        check!(error == want, "request {index} after abort: error {error}, want {want}");
    }
    check!(wait(quick) == (0, 256), "queued quick request");
    let bytes = read_unit(unit0);
    for index in 0..8 {
        let want = if index % 2 == 1 && index < 6 { index as u8 + 1 } else { 0xA0 + index as u8 };
        check!(bytes[index * 8] == want, "data at {index} after abort: {}, want {want}", bytes[index * 8]);
    }

    // A finished request whose node still says NT_MESSAGE, as a copy of a
    // queued request does: AbortIO leaves it, and its stale links, alone.
    let finished = requests[0];
    let mut decoys: [t::Node; 2] = unsafe { core::mem::zeroed() };
    // SAFETY: the request is finished and ours; the decoys outlive the call.
    unsafe {
        let node = &raw mut (*finished).io_Message.mn_Node;
        (*node).ln_Type = t::NT_MESSAGE as u8;
        (*node).ln_Pred = &raw mut decoys[0];
        (*node).ln_Succ = &raw mut decoys[1];
        exec::AbortIO(exec_base(), finished.cast());
    }
    let untouched = decoys.iter().all(|decoy| decoy.ln_Succ.is_null() && decoy.ln_Pred.is_null());
    // SAFETY: the port is this task's; every request sent so far was waited for.
    let replied = unsafe { !exec::GetMsg(exec_base(), port).is_null() };
    check!(untouched && !replied && result(finished).0 == 0, "abort of a finished request: links untouched {untouched}, replied {replied}");

    // FLUSH aborts everything queued; RESET also restarts a stopped unit.
    check!(do_io(unit0, t::CMD_STOP as u16, null_mut(), 0, 0).0 == 0, "stop for flush");
    for io in &requests[..4] {
        send(*io, t::CMD_UPDATE as u16, null_mut(), 0, 0);
    }
    check!(do_io(unit0, t::CMD_FLUSH as u16, null_mut(), 0, 0).0 == 0, "flush");
    check!(requests[..4].iter().all(|io| wait(*io).0 == t::IOERR_ABORTED as i8), "flushed requests aborted");
    for io in &requests[..2] {
        send(*io, t::CMD_UPDATE as u16, null_mut(), 0, 0);
    }
    check!(do_io(unit0, t::CMD_RESET as u16, null_mut(), 0, 0).0 == 0, "reset");
    check!(requests[..2].iter().all(|io| wait(*io).0 == t::IOERR_ABORTED as i8), "reset aborts queue");
    check!(do_io(unit0, t::CMD_UPDATE as u16, null_mut(), 0, 0).0 == 0, "unit runs after reset");

    // Payload checks and CMD_CLEAR.
    let mut buffer = [0u8; 16];
    check!(do_io(unit0, t::CMD_READ as u16, buffer.as_mut_ptr(), 16, 250).0 == t::IOERR_BADLENGTH as i8, "read past end");
    check!(do_io(unit0, t::CMD_WRITE as u16, null_mut(), 4, 0).0 == t::IOERR_BADADDRESS as i8, "null data");
    check!(do_io(unit0, t::CMD_READ as u16, buffer.as_mut_ptr(), 0, 0) == (0, 0), "empty read");
    check!(do_io(unit0, t::CMD_CLEAR as u16, null_mut(), 0, 0).0 == 0, "clear");
    check!(read_unit(unit0) == [0; 256], "cleared unit");

    // A unit's second opener shares its state; the state goes with the last close.
    check!(do_io(unit0, t::CMD_WRITE as u16, buffer.as_mut_ptr(), 1, 0).0 == 0, "write before reopen");
    let again = open(ASYNC, 0, port).expect("second open of unit 0");
    check!(unit_opens(again) == 2 && device_opens(again) == 3, "shared unit open counts");
    close(again);
    check!(unit_opens(unit0) == 1, "unit count after close");
    for io in requests {
        delete(io);
    }
    close(unit0);
    let unit0 = open(ASYNC, 0, port).expect("reopen unit 0");
    check!(do_io(unit0, WRITES, null_mut(), 0, 0) == (0, 0), "fresh unit state after last close");
    close(unit0);
    close(unit1);

    // An exclusive unit takes one opener.
    let first = open(EXCLUSIVE, 0, port).expect("open exclusive unit");
    check!(open(EXCLUSIVE, 0, port) == Err(t::IOERR_UNITBUSY as i8), "exclusive unit busy");
    check!(do_io(first, t::CMD_RESET as u16, null_mut(), 0, 0).0 == 0, "exclusive reset");
    close(first);
    close(open(EXCLUSIVE, 0, port).expect("reopen exclusive unit"));
    if !quiet {
        println!("exercise done");
    }
}

/// Exec's Forbid and Disable nesting: (-1, -1) outside both.
fn nesting() -> (i8, i8) {
    // SAFETY: plain reads of two ExecBase bytes.
    unsafe { ((*exec_base()).TDNestCnt, (*exec_base()).IDNestCnt) }
}

/// Whether the unit's queue is empty; one aligned read, so no Disable.
fn queue_empty(io: Io) -> bool {
    // SAFETY: `io` is open, so its unit and the unit's port are live.
    unsafe {
        let list = &raw mut (*(*io).io_Unit).unit_MsgPort.mp_MsgList;
        (*list).lh_TailPred == list.cast()
    }
}

/// The last close of a unit whose task is inside a handler must wait for the
/// handler and reply its request. Another thread releases the handler while
/// this one is inside CloseDevice.
fn close_while_running(port: *mut t::MsgPort) {
    let unit0 = open(ASYNC, 0, port).expect("open unit 0 to hold");
    let unit1 = open(ASYNC, 1, port).expect("open unit 1 to release");
    let hold = copy(unit0, port);
    send(hold, HOLD, null_mut(), 0, 1 << 30);
    for _ in 0..100 {
        if queue_empty(unit0) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let (taken, running) = (queue_empty(unit0), !done(hold));
    check!(taken && running, "hold before close: taken {taken}, running {running}");
    // SAFETY: unit 1 stays open until the releaser is joined.
    let (device, unit) = unsafe { ((*unit1).io_Device as usize, (*unit1).io_Unit as usize) };
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        // SAFETY: a port and request of this thread, on unit 1, freed below.
        unsafe {
            let port = exec::CreateMsgPort(exec_base());
            let io = new_request(port);
            (*io).io_Device = device as *mut t::Device;
            (*io).io_Unit = unit as *mut t::Unit;
            let error = do_io(io, RELEASE, null_mut(), 0, 0).0;
            delete(io);
            exec::DeleteMsgPort(exec_base(), port);
            error
        }
    });
    // SAFETY: unit 0's other request is the hold, which the close must finish.
    unsafe { exec::CloseDevice(exec_base(), unit0.cast()) };
    let replied = done(hold);
    let (error, rounds) = result(hold);
    check!(replied && error == 0, "request running at the last close: replied {replied}, error {error}, rounds {rounds}");
    let released = releaser.join();
    check!(matches!(released, Ok(0)), "release on unit 1: {released:?}");
    // A request never replied is left alone, in case the device still has it.
    if replied {
        wait(hold);
        delete(hold);
    }
    delete(unit0);
    close(unit1);
}

/// A handler that panics on the unit task fails its request and the one
/// queued behind it; the device then runs no handler and opens no unit, but
/// closes and expunges.
fn queued_panic(port: *mut t::MsgPort) {
    let unit0 = open(ASYNC, 0, port).expect("open unit 0 to panic");
    let unit1 = open(ASYNC, 1, port).expect("open unit 1 beside a panic");
    check!(do_io(unit0, 27, null_mut(), 0, 0) == (0, 27), "attach to shared SD semaphore");
    let (failing, behind) = (copy(unit0, port), copy(unit0, port));
    let mut bytes = [7u8; 4];
    check!(do_io(unit0, t::CMD_STOP as u16, null_mut(), 0, 0).0 == 0, "stop before panic");
    send(failing, FAIL, null_mut(), 0, 0);
    send(behind, t::CMD_WRITE as u16, bytes.as_mut_ptr(), 4, 0);
    check!(do_io(unit0, t::CMD_START as u16, null_mut(), 0, 0).0 == 0, "start into panic");
    let (failed, queued) = (wait(failing).0, wait(behind).0);
    check!(failed == ABORTED && queued == ABORTED, "queued panic: request error {failed}, behind it {queued}");
    check!(bus_available(), "SD semaphore released after worker panic");
    broken_device(unit1, port, "queued panic");
    delete(failing);
    delete(behind);
    close(unit0);
    close(unit1);
}

/// A quick handler that panics inside BeginIO fails its request inline and
/// gives back the caller's Forbid as it was.
fn quick_panic(port: *mut t::MsgPort) {
    let unit0 = open(ASYNC, 0, port).expect("open unit 0 to panic quick");
    set(unit0, FAIL_QUICK, null_mut(), 0, 0);
    // SAFETY: Forbid and Permit pair up around the call; DoIO completes inline.
    let inside = unsafe {
        exec::Forbid(exec_base());
        exec::DoIO(exec_base(), unit0.cast());
        let inside = nesting();
        exec::Permit(exec_base());
        inside
    };
    let error = result(unit0).0;
    check!(error == ABORTED && inside == (0, -1), "quick panic: error {error}, nesting {inside:?} under one Forbid");
    broken_device(unit0, port, "quick panic");
    close(unit0);
}

/// What a broken device still does: built-in commands answer, handlers fail
/// with IOERR_ABORTED, and no unit opens.
fn broken_device(io: Io, port: *mut t::MsgPort, after: &str) {
    let mut bytes = [0u8; 4];
    let read = do_io(io, t::CMD_READ as u16, bytes.as_mut_ptr(), 4, 0).0;
    let quick = do_io(io, SIZE, null_mut(), 0, 0).0;
    let stop = do_io(io, t::CMD_STOP as u16, null_mut(), 0, 0).0;
    let start = do_io(io, t::CMD_START as u16, null_mut(), 0, 0).0;
    check!(read == ABORTED && quick == ABORTED && stop == 0 && start == 0,
           "after {after}: read {read}, quick {quick}, stop {stop}, start {start}");
    let reopened = open(ASYNC, 1, port);
    check!(reopened == Err(t::IOERR_OPENFAIL as i8), "open after {after}: {reopened:?}");
    if let Ok(io) = reopened {
        close(io);
    }
    check!(nesting() == (-1, -1), "nesting after {after}: {:?}", nesting());
}

/// Each section loads the device fresh, since a panic breaks it for good.
fn hazards(port: *mut t::MsgPort) {
    close_while_running(port);
    flush();
    queued_panic(port);
    flush();
    check!(!loaded(ASYNC), "device expunged after a queued panic");
    quick_panic(port);
    flush();
    check!(!loaded(ASYNC), "device expunged after a quick panic");
}

fn main() {
    // SAFETY: a fresh port, deleted at the end.
    let port = unsafe { exec::CreateMsgPort(exec_base()) };
    assert!(!port.is_null());
    if std::env::args().any(|arg| arg == "--ram-devices") {
        assert!(!loaded(ASYNC) && !loaded(EXCLUSIVE), "test resident already loaded");
        RAM_DEVICES.store(true, Relaxed);
    }
    if let Some(mode) = std::env::args().find(|a| a == "--trackdisk-changes" || a == "--cd-media-changes") {
        let result = if mode == "--trackdisk-changes" { trackdisk_change::fixture(port) }
            else { trackdisk_change::cd(port) };
        unsafe { exec::DeleteMsgPort(exec_base(), port) };
        if let Err(reason) = result { println!("FAIL trackdisk changes: {reason}"); std::process::exit(20); }
        return;
    }
    if let Some(mode) = std::env::args().find(|arg| arg == "--storage-dma" || arg == "--storage-dma-absent" || arg == "--storage-eject") {
        let result = if mode == "--storage-eject" {
            storage_dma::eject(port)
        } else {
            storage_dma::run(port, mode.ends_with("-absent"))
        };
        unsafe { exec::DeleteMsgPort(exec_base(), port) };
        if let Err(reason) = result {
            println!("FAIL storage DMA: {reason}");
            std::process::exit(20);
        }
        return;
    }
    // The first run loads both devices and settles one-time allocations.
    exercise(port, false);
    let before = flush();
    exercise(port, true);
    let after = flush();
    check!(!loaded(ASYNC) && !loaded(EXCLUSIVE), "devices expunged");
    check!(before == after, "memory after expunge: {before} before, {after} after");
    for _ in 0..2 {
        let keep = open(ASYNC, 0, port).expect("healthy unit");
        check!(open(ASYNC, 3, port) == Err(t::IOERR_OPENFAIL as i8), "constructor panic refused");
        check!(device_opens(keep) == 1, "constructor panic released reservation");
        check!(open(ASYNC, 1, port) == Err(t::IOERR_OPENFAIL as i8), "broken device rejects opens");
        close(keep);
        flush();
        check!(!loaded(ASYNC), "constructor panic did not pin resident");
    }
    // Twice again: the first run settles the thread's and the timer's allocations.
    hazards(port);
    let before = flush();
    hazards(port);
    let after = flush();
    check!(before == after, "memory over a close while running and two panics: {before} before, {after} after");
    // SAFETY: no request uses the port any more.
    unsafe { exec::DeleteMsgPort(exec_base(), port) };
    match FAILURES.load(Relaxed) {
        0 => println!("PASS device runtime: SD semaphore claim, inline refusal, panic release, fallible open, retry, shared state, constructor panic, async units, abort, flush, reset, quick I/O, query, payloads, open counts, exclusive, expunge, memory, close while running, panics"),
        failures => {
            println!("FAIL device runtime: {failures} checks");
            std::process::exit(20);
        }
    }
}
