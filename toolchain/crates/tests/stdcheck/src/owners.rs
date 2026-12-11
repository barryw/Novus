//! amiga-core owners outside the NDK wrappers give back what they hold: an
//! RDB model its filesystem images, bsdsocket.library its sockets, and a
//! disk its buffered writes and its motor; when dropped, when what they were
//! made from is dropped, and however the program ends.

use crate::Check;
use amiga_core::blockdev::BlockDevice;
use amiga_core::bsdsocket::SocketLibrary;
use amiga_core::rdb::{Block, Disk, FileSys, Model, OK, RdbSession};
use amiga_core::{Dos, InstancePorts, IoDevice, Library, forward_instance, public_port_exists};
use amiga_sys::types as t;
use std::ffi::CStr;
use std::io::{ErrorKind, Read};
use std::net::{TcpListener, TcpStream};
use std::process::{self, Command};
use std::time::{Duration, Instant};
use std::{env, thread};

/// The filesystem image's size: far above std's small blocks, so freeing it
/// shows in AvailMem at once.
const IMAGE: i64 = 192 * 1024;
/// What other tasks may allocate or free while a check runs.
const SLACK: i64 = 64 * 1024;
/// The public port of the child that holds these owners.
const HOLD: &CStr = c"NOVUS-CORE-HOLD";
const FLOPPY: &CStr = c"trackdisk.device";

pub fn check() -> Check {
    images()?;
    sockets()?;
    disk_motor()?;
    exit()
}

/// An RDB on a RAM disk.
struct Ram(Vec<Block>);

impl Disk for &mut Ram {
    fn read(&mut self, block: u32, buf: &mut Block) -> bool {
        self.0.get(block as usize).map(|stored| *buf = *stored).is_none()
    }
    fn write(&mut self, block: u32, buf: &Block) -> bool {
        self.0.get_mut(block as usize).map(|stored| *stored = *buf).is_none()
    }
}

/// A RAM disk whose RDB holds one filesystem image of `IMAGE` bytes.
fn ram_with_filesystem() -> Result<Ram, String> {
    let mut disk = Ram(vec![Block::ZERO; 512]);
    let mut model = Box::new(Model::zeroed());
    model.init(100, 16, 63);
    let mut image = vec![0x4e; IMAGE as usize];
    image[..4].copy_from_slice(&[0, 0, 3, 0xf3]);
    let added = model.add_filesystem_image(&image, b"PFS", 0x5046_5303, 0);
    let saved = model.serialize(&mut &mut disk);
    if added != 0 || saved != OK {
        return Err(format!("RDB image: add {added}, serialize {saved}"));
    }
    Ok(disk)
}

fn free() -> i64 {
    // SAFETY: AvailMem takes any requirements.
    i64::from(unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) })
}

/// Each safe edit that drops a filesystem image frees it at once, and
/// dropping the session frees the rest.
fn images() -> Check {
    let mut disk = ram_with_filesystem()?;
    // std keeps the 32 KiB chunks its small blocks come from: any the first
    // read needs is taken before the baseline.
    drop(RdbSession::read(&mut disk).map_err(|error| format!("RDB: read: {error}"))?);
    let edits: [(&str, bool, fn(&mut Model)); 6] = [
        ("init", true, |model| model.init(100, 16, 63)),
        ("num_fs = 0", false, |model| model.num_fs = 0),
        ("header replaced", true, |model| model.fs[0] = FileSys::zeroed()),
        ("remove_filesystem", true, |model| {
            model.remove_filesystem(0);
        }),
        ("image replaced", true, |model| {
            let _ = model.fs[0].set_seg(&[0, 0, 3, 0xf3]);
        }),
        ("nothing", false, |_| {}),
    ];
    for (what, frees_now, edit) in edits {
        let before = free();
        let mut session = RdbSession::read(&mut disk).map_err(|error| format!("RDB {what}: read: {error}"))?;
        let held = free();
        edit(session.model_mut());
        let edited = free();
        drop(session);
        let after = free();
        let freed = edited + SLACK / 4 > held + IMAGE;
        if before - held < IMAGE || freed != frees_now || after + SLACK / 4 < before {
            return Err(format!("RDB {what}: {before} bytes free before, {held} once read, {edited} after the edit, {after} once dropped"));
        }
    }
    Ok(())
}

/// What a read of the far end of a connection sees in a short wait.
fn peer(stream: &mut TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut byte = [0];
    match stream.read(&mut byte) {
        Ok(0) => "closed".into(),
        Err(error) if error.kind() == ErrorKind::ConnectionReset => "closed".into(),
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => "open".into(),
        Ok(count) => format!("{count} bytes"),
        Err(error) => format!("{error} ({:?})", error.kind()),
    }
}

fn stack_present() -> bool {
    let present = Library::open(c"bsdsocket.library", 3).is_some();
    if !present {
        println!("core: no bsdsocket.library, socket checks skipped");
    }
    present
}

/// A stream that is forgotten is closed when its library is dropped.
fn sockets() -> Check {
    if !stack_present() {
        return Ok(());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(crate::text)?;
    let port = listener.local_addr().map_err(crate::text)?.port();
    let dos = Dos::open(37).ok_or("cannot open dos.library")?;
    let library = SocketLibrary::open(&dos).map_err(|error| format!("SocketLibrary::open: {error:?}"))?;
    let stream = library.connect(c"127.0.0.1", port, false, 400).map_err(|error| format!("connect: {error:?}"))?;
    let (mut accepted, _) = listener.accept().map_err(crate::text)?;
    std::mem::forget(stream);
    let held = peer(&mut accepted);
    drop(library);
    let after = peer(&mut accepted);
    if held != "open" || after != "closed" {
        return Err(format!("a forgotten stream: {held} while its library was open, {after} once it was dropped"));
    }
    Ok(())
}

/// What TD_MOTOR says DF0:'s motor was before it set it to `on`; `None`
/// when there is no trackdisk.device unit 0 or the command failed.
fn motor(on: bool) -> Option<u32> {
    let mut device = IoDevice::open(FLOPPY, 0)?;
    // SAFETY: TD_MOTOR transfers no data.
    let (error, was) = unsafe { device.do_io(t::TD_MOTOR, std::ptr::null_mut(), on.into(), 0) };
    (error == 0).then_some(was)
}

/// Whether DF0: has a disk, without starting its motor.
fn floppy_present() -> bool {
    let present = BlockDevice::open(FLOPPY, 0).is_some_and(|mut floppy| floppy.media_present());
    if !present {
        println!("core: no disk in DF0:, motor checks skipped");
    }
    present
}

/// A disk that was read has its motor stopped when it is closed.
fn disk_motor() -> Check {
    if !floppy_present() {
        return Ok(());
    }
    let mut floppy = BlockDevice::open(FLOPPY, 0).ok_or("DF0: did not open")?;
    let mut block = Block::ZERO;
    if floppy.read(0, &mut block) {
        return Err("reading block 0 of DF0: failed".into());
    }
    let spinning = motor(true);
    drop(floppy);
    let after = motor(false);
    if spinning != Some(1) || after != Some(0) {
        return Err(format!("DF0: motor {spinning:?} after a read, {after:?} once the device was closed"));
    }
    Ok(())
}

/// A child that holds an RDB image, a stream to this program and DF0:'s
/// running motor gives each back however it ends.
fn exit() -> Check {
    let program = env::current_exe().map_err(crate::text)?;
    let listener = if stack_present() { Some(TcpListener::bind("127.0.0.1:0").map_err(crate::text)?) } else { None };
    let port = match &listener {
        Some(listener) => listener.local_addr().map_err(crate::text)?.port(),
        None => 0,
    };
    let floppy = floppy_present();
    // What this program keeps after its first child and first clock read
    // is taken before the baseline.
    let _ = Instant::now();
    Command::new(&program).arg("--novus-child-exit").status().map_err(crate::text)?;
    for (mode, code) in [("panic", 20), ("exit", 7), ("forget", 0), ("break", 5)] {
        let before = free();
        let mut child = Command::new(&program).args(["--novus-child-hold-core", mode, &port.to_string()]).spawn().map_err(crate::text)?;
        let started = Instant::now();
        while !public_port_exists(HOLD) {
            if started.elapsed() > Duration::from_secs(20) || child.try_wait().map_err(crate::text)?.is_some() {
                let _ = child.kill();
                return Err(format!("{mode}: the child did not take hold: {:?}", child.try_wait()));
            }
            thread::sleep(Duration::from_millis(20));
        }
        // The child connected before it claimed the port.
        let mut accepted = match &listener {
            Some(listener) => Some(listener.accept().map_err(|error| format!("{mode}: accept: {error}"))?.0),
            None => None,
        };
        let held = free();
        let open = accepted.as_mut().map(peer);
        let spinning = if floppy { motor(true) } else { None };
        if open.as_deref().is_some_and(|state| state != "open") || (floppy && spinning != Some(1)) {
            let _ = child.kill();
            return Err(format!("{mode}: while held: stream {open:?}, DF0: motor {spinning:?}"));
        }
        if mode == "break" {
            child.kill().map_err(crate::text)?;
        } else if forward_instance(HOLD, 0).is_none() {
            let _ = child.kill();
            return Err(format!("{mode}: the child's port went away"));
        }
        let status = child.wait().map_err(crate::text)?;
        if status.code() != Some(code) {
            return Err(format!("{mode}: the child returned {:?}, not {code}", status.code()));
        }
        // The child's program is unloaded once it has ended.
        let mut after = free();
        let ended = Instant::now();
        while after + SLACK < before && ended.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(50));
            after = free();
        }
        let closed = accepted.as_mut().map(peer);
        let stopped = if floppy { motor(false) } else { None };
        let listed = public_port_exists(HOLD);
        if after + SLACK < before || closed.as_deref().is_some_and(|state| state != "closed") || (floppy && stopped != Some(0)) || listed {
            return Err(format!("{mode}: {before} bytes free before the child, {held} while it held, {after} after; stream {closed:?}; DF0: motor {stopped:?}; port listed {listed}"));
        }
    }
    Ok(())
}

/// `--novus-child-hold-core MODE PORT`: holds an RDB image, a stream to PORT
/// on this machine (none for 0) and, when DF0: has a disk, its motor running
/// after a read; claims `HOLD` to say so; then ends as MODE says when a
/// request comes to `HOLD`, or with Ctrl-C.
pub fn hold(mode: &str, port: &str) {
    let Some(dos) = Dos::open(37) else { process::exit(30) };
    let Ok(mut disk) = ram_with_filesystem() else { process::exit(31) };
    let Ok(session) = RdbSession::read(&mut disk) else { process::exit(32) };
    let port: u16 = port.parse().unwrap_or(0);
    let library = match port {
        0 => None,
        _ => Some(SocketLibrary::open(&dos).unwrap_or_else(|_| process::exit(33))),
    };
    let stream = library.as_ref().map(|library| library.connect(c"127.0.0.1", port, false, 400).unwrap_or_else(|_| process::exit(34)));
    let floppy = BlockDevice::open(FLOPPY, 0).and_then(|mut floppy| floppy.media_present().then_some(floppy)).map(|mut floppy| {
        let mut block = Block::ZERO;
        if floppy.read(0, &mut block) {
            process::exit(35);
        }
        floppy
    });
    let Ok(ports) = InstancePorts::claim([HOLD], &[]) else { process::exit(36) };
    let mut told = false;
    while !told {
        ports.drain(|_| {
            told = true;
            0
        });
        // std ends the program with code 5 when a sleep sees Ctrl-C.
        thread::sleep(Duration::from_millis(20));
    }
    match mode {
        "panic" => panic!("deliberate panic while holding"),
        "exit" => process::exit(7),
        _ => {
            // Each before what it borrows.
            std::mem::forget(ports);
            std::mem::forget(floppy);
            std::mem::forget(stream);
            std::mem::forget(library);
            std::mem::forget(session);
            std::mem::forget(disk);
            std::mem::forget(dos);
        }
    }
}
