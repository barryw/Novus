//! Starts DOS handlers as DOS does for a mount, from a node of the probe's
//! own, and checks what a client sees.
//!
//! `handlerprobe <handler-stub> [<probehandler>]`: `handler-stub` starts,
//! answers, and stops. Given `probehandler` too, a `handler::serve` handler
//! stops and refuses what is queued behind `ACTION_DIE`, a `serve` handler
//! panics inside a packet, and a `handler::run` handler panics inside a
//! `FileSystem` method while a client holds a lock. Every handler that ends
//! must leave its image unloaded. Each check prints one PASS or FAIL line;
//! on the code before this check, a panic leaves the probe waiting for a
//! reply for ever.

use amiga_core::Dos;
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::{CStr, CString};

/// A packet type no DOS action uses: probehandler panics answering it.
const PANIC: i32 = 0x7f00;
/// A packet type no handler knows.
const UNKNOWN: i32 = 0x7fff;
/// What probehandler's raw handler answers `ACTION_LOCATE_OBJECT` with.
const RAW_LOCK: i32 = 0x1234;
/// The error a stopped handler answers with.
const REFUSED: i32 = t::ERROR_DEVICE_NOT_MOUNTED as i32;
const NOT_KNOWN: i32 = t::ERROR_ACTION_NOT_KNOWN as i32;
/// The volume probehandler's `run` handler adds.
const VOLUME: &CStr = c"HProbe";

type Check = fn(&Dos, &str) -> Result<(), String>;

fn main() {
    let Some(dos) = Dos::startup() else { println!("FAIL handler DOS"); return; };
    let mut arguments = std::env::args().skip(1);
    let stub = arguments.next().unwrap_or_else(|| "SYS:L/handler-stub".into());
    match stub_stops(&dos, &stub) {
        Ok(()) => println!("PASS DOS handler startup, dispatch, and stop"),
        Err(message) => println!("FAIL handler {message}"),
    }
    let Some(target) = arguments.next() else { return };
    let checks: [(&str, Check); 3] = [("serve stop", serve_stops), ("serve panic", serve_panics), ("run panic", run_panics)];
    for (name, check) in checks {
        match check(&dos, &target) {
            Ok(()) => println!("PASS handler {name}"),
            Err(message) => println!("FAIL handler {name}: {message}"),
        }
    }
}

/// The node DOS passes in `ACTION_STARTUP`. A BPTR needs four-byte alignment.
#[repr(C, align(4))]
struct Node(t::DosList);

/// A BCPL string packet argument.
#[repr(C, align(4))]
struct Bstr([u8; 32]);

impl Bstr {
    fn new(text: &str) -> Box<Self> {
        let mut bstr = Box::new(Bstr([0; 32]));
        bstr.0[0] = text.len() as u8;
        bstr.0[1..=text.len()].copy_from_slice(text.as_bytes());
        bstr
    }

    fn bptr(&self) -> i32 {
        (self as *const Self as usize >> 2) as i32
    }
}

/// A handler process the probe started.
struct Handler {
    dos: dos::Base,
    name: &'static CStr,
    port: *mut t::MsgPort,
    /// Leaked: a handler that does not end may still read it. The handler
    /// writes it, so it is only read through the pointer.
    node: *mut Node,
    /// Bytes of the loaded image.
    image: u32,
    /// Free memory before the image was loaded.
    before: u32,
}

impl Handler {
    /// Loads `path`, starts it as process `name` from a node that holds the
    /// image, as a mount's does, and sends `ACTION_STARTUP`.
    fn start(dos: &Dos, path: &str, name: &'static CStr) -> Result<Self, String> {
        let base = dos.raw();
        let path = CString::new(path).map_err(|_| "path contains NUL".to_string())?;
        // SAFETY: an all-zero DosList is a node with nothing set.
        let node: *mut Node = Box::leak(Box::new(Node(unsafe { core::mem::zeroed() })));
        // SAFETY: AvailMem only reads the memory lists.
        let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        // SAFETY: the name is NUL-terminated. The image is handed to the
        // handler, which has DOS unload it when its process ends.
        let segment = unsafe { dos::LoadSeg(base, path.as_ptr().cast()) };
        if segment.is_null() {
            return Err(format!("LoadSeg {path:?}"));
        }
        let image = image_bytes(segment);
        // SAFETY: the node is the probe's; the handler variant is the one a device uses.
        unsafe { (*node).0.dol_misc.dol_handler.dol_SegList = segment };
        // SAFETY: CreateProc takes the live segment and starts a DOS process.
        let port = unsafe { dos::CreateProc(base, name.as_ptr().cast(), 0, segment, 8192) };
        if port.is_null() {
            return Err("CreateProc".into());
        }
        let node_bptr = (node as usize >> 2) as i32;
        // SAFETY: the node lives for ever; the handler reads it as DOS's.
        let started = unsafe { dos::DoPkt(base, port, t::ACTION_STARTUP as i32, 0, 0, node_bptr, 0, 0) };
        let handler = Self { dos: base, name, port, node, image, before };
        if started == 0 || handler.task() != port {
            return Err(format!("startup {started}, node task {:?}, port {port:?}", handler.task()));
        }
        Ok(handler)
    }

    /// The port the node points at.
    fn task(&self) -> *mut t::MsgPort {
        // SAFETY: the handler writes the field only while the probe waits on it.
        unsafe { core::ptr::read_volatile(&raw const (*self.node).0.dol_Task) }
    }

    /// Sends a packet and waits for its `(Res1, Res2)`.
    fn send(&self, action: i32, arguments: [i32; 3]) -> (i32, i32) {
        // SAFETY: the arguments are what each action sent here takes; DoPkt
        // sets IoErr to Res2.
        unsafe {
            let result = dos::DoPkt(self.dos, self.port, action, arguments[0], arguments[1], arguments[2], 0, 0);
            (result, dos::IoErr(self.dos))
        }
    }

    /// Waits up to ten seconds for the process to end, then checks that its
    /// image was unloaded with it: less than half of it is still missing
    /// from free memory.
    fn ended(&self) -> Result<(), String> {
        let mut waits = 0;
        // SAFETY: FindTask only compares names.
        while !unsafe { exec::FindTask(exec_base(), self.name.as_ptr().cast()) }.is_null() {
            if waits == 200 {
                return Err(format!("process {:?} still running after 10 s", self.name));
            }
            // SAFETY: Delay has no preconditions.
            unsafe { dos::Delay(self.dos, 5) };
            waits += 1;
        }
        // SAFETY: as in `start`.
        let after = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        let kept = self.before.saturating_sub(after);
        if kept >= self.image / 2 {
            return Err(format!("image still loaded: {kept} bytes not given back (free {} before, {after} after; image {} bytes)",
                self.before, self.image));
        }
        Ok(())
    }
}

/// Bytes of a loaded image: each segment's size is the longword before it.
fn image_bytes(mut segment: t::BPTR) -> u32 {
    let mut bytes = 0;
    while !segment.is_null() {
        let at = ((segment.0 as usize) << 2) as *const u32;
        // SAFETY: LoadSeg made the segment list: a size, then the next BPTR.
        unsafe {
            bytes += *at.sub(1);
            segment = t::BPTR(*at as i32);
        }
    }
    bytes
}

fn volume_listed(dos: dos::Base) -> bool {
    let flags = t::LDF_VOLUMES | t::LDF_READ;
    // SAFETY: the list is read under its lock; the name is NUL-terminated.
    unsafe {
        let list = dos::LockDosList(dos, flags);
        let found = !dos::FindDosEntry(dos, list, VOLUME.as_ptr().cast(), t::LDF_VOLUMES).is_null();
        dos::UnLockDosList(dos, flags);
        found
    }
}

fn stub_stops(dos: &Dos, path: &str) -> Result<(), String> {
    let handler = Handler::start(dos, path, c"stub handler")?;
    let (unknown, error) = handler.send(UNKNOWN, [0; 3]);
    if unknown != 0 || error != NOT_KNOWN {
        return Err(format!("unknown {unknown} {error}"));
    }
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3]);
    if stopped == 0 {
        return Err(format!("stop {stopped} {error}"));
    }
    handler.ended()
}

/// `ACTION_DIE` and a packet queued behind it: DIE succeeds, the other is
/// refused, the node no longer points at the process, and the process ends
/// with its image unloaded.
fn serve_stops(dos: &Dos, path: &str) -> Result<(), String> {
    let handler = Handler::start(dos, path, c"serve stop")?;
    let (result, error) = handler.send(UNKNOWN, [0; 3]);
    if result != 0 || error != NOT_KNOWN {
        return Err(format!("callback answered unknown with {result} {error}, not 0 {NOT_KNOWN}"));
    }
    let base = dos.raw();
    // SAFETY: the port and packets are this function's and freed below,
    // after both replies are back. Forbid queues both packets before the
    // handler can run.
    unsafe {
        let replies = exec::CreateMsgPort(exec_base());
        let die = dos::AllocDosObject(base, t::DOS_STDPKT, core::ptr::null()).cast::<t::DosPacket>();
        let behind = dos::AllocDosObject(base, t::DOS_STDPKT, core::ptr::null()).cast::<t::DosPacket>();
        if replies.is_null() || die.is_null() || behind.is_null() {
            return Err("no memory for the packets".into());
        }
        (*die).dp_Type = t::ACTION_DIE as i32;
        (*behind).dp_Type = UNKNOWN;
        exec::Forbid(exec_base());
        dos::SendPkt(base, die, handler.port, replies);
        dos::SendPkt(base, behind, handler.port, replies);
        exec::Permit(exec_base());
        let mut replied = 0;
        while replied < 2 {
            exec::WaitPort(exec_base(), replies);
            while !exec::GetMsg(exec_base(), replies).is_null() {
                replied += 1;
            }
        }
        let (died, refused) = (((*die).dp_Res1, (*die).dp_Res2), ((*behind).dp_Res1, (*behind).dp_Res2));
        dos::FreeDosObject(base, t::DOS_STDPKT, die.cast());
        dos::FreeDosObject(base, t::DOS_STDPKT, behind.cast());
        exec::DeleteMsgPort(exec_base(), replies);
        if died.0 == 0 {
            return Err(format!("ACTION_DIE answered {} {}", died.0, died.1));
        }
        if refused != (0, REFUSED) {
            return Err(format!("packet behind ACTION_DIE answered {} {}, not 0 {REFUSED}", refused.0, refused.1));
        }
    }
    if !handler.task().is_null() {
        return Err(format!("node still points at {:?} after ACTION_DIE", handler.task()));
    }
    handler.ended()
}

/// A panic inside a packet: that packet and every later one fail without
/// reaching the callback, a lock is still freed, and the node no longer
/// points at the process. The process stays, as `serve` documents.
fn serve_panics(dos: &Dos, path: &str) -> Result<(), String> {
    let handler = Handler::start(dos, path, c"serve panic")?;
    let (lock, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0; 3]);
    if lock != RAW_LOCK {
        return Err(format!("lock answered {lock} {error}, not {RAW_LOCK}"));
    }
    let (result, error) = handler.send(PANIC, [0; 3]);
    if (result, error) != (0, REFUSED) {
        return Err(format!("panicking packet answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(UNKNOWN, [0; 3]);
    if (result, error) != (0, REFUSED) {
        return Err(format!("packet after the panic answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(t::ACTION_FREE_LOCK as i32, [lock, 0, 0]);
    if result == 0 {
        return Err(format!("ACTION_FREE_LOCK after the panic answered {result} {error}"));
    }
    if !handler.task().is_null() {
        return Err(format!("node still points at {:?} after the panic", handler.task()));
    }
    Ok(())
}

/// A panic in a `FileSystem` method while a client holds a lock: that
/// packet and later ones fail, the lock's memory stays the handler's until
/// it is freed, freeing it succeeds, and the process then ends with its
/// image unloaded, its volume gone from the DOS list, and the node no
/// longer pointing at it.
fn run_panics(dos: &Dos, path: &str) -> Result<(), String> {
    let (root, panic) = (Bstr::new(""), Bstr::new("panic"));
    let handler = Handler::start(dos, path, c"run panic")?;
    let mut waits = 0;
    while !volume_listed(dos.raw()) {
        if waits == 50 {
            return Err(format!("volume {VOLUME:?} not added"));
        }
        // SAFETY: Delay has no preconditions.
        unsafe { dos::Delay(dos.raw(), 1) };
        waits += 1;
    }
    let shared = t::SHARED_LOCK;
    let (lock, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, root.bptr(), shared]);
    if lock == 0 {
        return Err(format!("root lock failed with {error}"));
    }
    let (result, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, panic.bptr(), shared]);
    if (result, error) != (0, REFUSED) {
        return Err(format!("panicking lock answered {result} {error}, not 0 {REFUSED}"));
    }
    // SAFETY: the lock's memory stays the handler's until it is freed.
    let owner = unsafe { (*(((lock as u32) << 2) as usize as *const t::FileLock)).fl_Task };
    if owner != handler.port {
        return Err(format!("held lock's fl_Task is {owner:?}, not the handler's port {:?}", handler.port));
    }
    let (result, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, root.bptr(), shared]);
    if (result, error) != (0, REFUSED) {
        return Err(format!("lock after the panic answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(t::ACTION_FREE_LOCK as i32, [lock, 0, 0]);
    if result == 0 {
        return Err(format!("ACTION_FREE_LOCK after the panic answered {result} {error}"));
    }
    handler.ended()?;
    if !handler.task().is_null() {
        return Err(format!("node still points at {:?}", handler.task()));
    }
    if volume_listed(dos.raw()) {
        return Err(format!("volume {VOLUME:?} still in the DOS list"));
    }
    Ok(())
}
