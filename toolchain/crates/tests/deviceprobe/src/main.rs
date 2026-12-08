#![feature(asm_experimental_arch)]
//! Exercises the `#[amiga_device]` runtime through DEVS:device-async-smoke.device
//! and DEVS:device-macro-smoke.device: concurrent queued I/O on two units,
//! STOP/AbortIO/START, FLUSH, RESET, quick I/O, NSCMD_DEVICEQUERY, payload
//! checks, unit open counts, exclusive units, fresh unit state, expunge, and
//! memory after expunge. Prints PASS or FAIL lines.

use amiga_sys::{exec, exec_base, types as t};
use core::ffi::CStr;
use core::mem::size_of;
use core::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const ASYNC: &CStr = c"device-async-smoke.device";
const EXCLUSIVE: &CStr = c"device-macro-smoke.device";
const MANY: usize = 32;
const SIZE: u16 = 20;
const WRITES: u16 = 21;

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

fn open(name: &CStr, unit: u32, port: *mut t::MsgPort) -> Result<Io, i8> {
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
fn flush() {
    // SAFETY: the allocation fails; nothing is returned to free.
    let memory = unsafe { exec::AllocMem(exec_base(), 0x7fff_fff0, t::MEMF_PUBLIC) };
    assert!(memory.is_null());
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
    check!(commands == [1, 2, 3, 4, 5, 6, 7, 8, 20, 21, 0x4000], "supported commands {commands:x?}");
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
    check!(open(ASYNC, 2, port) == Err(t::IOERR_OPENFAIL as i8), "unit 2 is out of range");
    check!(device_opens(unit0) == 2 && unit_opens(unit0) == 1 && unit_opens(unit1) == 1,
           "open counts: device {}, units {} {}", device_opens(unit0), unit_opens(unit0), unit_opens(unit1));
    query(unit0);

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

fn main() {
    // SAFETY: a fresh port, deleted at the end.
    let port = unsafe { exec::CreateMsgPort(exec_base()) };
    assert!(!port.is_null());
    // The first run loads both devices and settles one-time allocations.
    exercise(port, false);
    flush();
    let before = unsafe { exec::AvailMem(exec_base(), 0) };
    exercise(port, true);
    flush();
    let after = unsafe { exec::AvailMem(exec_base(), 0) };
    check!(!loaded(ASYNC) && !loaded(EXCLUSIVE), "devices expunged");
    check!(before == after, "memory after expunge: {before} before, {after} after");
    // SAFETY: no request uses the port any more.
    unsafe { exec::DeleteMsgPort(exec_base(), port) };
    match FAILURES.load(Relaxed) {
        0 => println!("PASS device runtime: async units, abort, flush, reset, quick I/O, query, payloads, open counts, exclusive, expunge, memory"),
        failures => {
            println!("FAIL device runtime: {failures} checks");
            std::process::exit(20);
        }
    }
}
