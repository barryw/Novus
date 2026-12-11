//! Starts DOS handlers as DOS does for a mount, from a node of the probe's
//! own, and checks what a client sees.
//!
//! `handlerprobe <handler-stub> [<probehandler>]`: `handler-stub` starts,
//! answers, and stops. Given `probehandler` too, a `handler::serve` handler
//! stops and refuses what is queued behind `ACTION_DIE`, a `serve` handler
//! panics inside a packet, and a `handler::run` handler panics inside a
//! `FileSystem` method while a client holds a lock. A handler that cannot
//! start for want of memory, and a second handler started from an image
//! that already runs one, as two units mounted from one `FileSystem.resource`
//! entry are, must refuse `ACTION_STARTUP` as `ReplyPkt` does. Every handler
//! that ends must leave its image unloaded. Each check prints one PASS or
//! FAIL line. A packet left unanswered fails its check after a while, with
//! what the handler's process was doing, rather than leaving the probe
//! waiting for ever.

use amiga_core::Dos;
use amiga_core::mount::{HandlerImage, MountSpec, mount_default_filesystem, remove_dos_node};
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::{CStr, CString};
use std::fmt::Write;
use std::mem::offset_of;
use std::ptr;

/// A packet type no DOS action uses: probehandler panics answering it.
const PANIC: i32 = 0x7f00;
/// A packet type no handler knows.
const UNKNOWN: i32 = 0x7fff;
/// What probehandler's raw handler answers `ACTION_LOCATE_OBJECT` with.
const RAW_LOCK: i32 = 0x1234;
/// The error a stopped handler answers with.
const REFUSED: i32 = t::ERROR_DEVICE_NOT_MOUNTED as i32;
const NOT_KNOWN: i32 = t::ERROR_ACTION_NOT_KNOWN as i32;
const NO_MEMORY: i32 = t::ERROR_NO_FREE_STORE as i32;
const IN_USE: i32 = t::ERROR_OBJECT_IN_USE as i32;
/// What a packet's results hold until a handler answers it: `ReplyPkt`
/// writes both, `ReplyMsg` neither.
const UNANSWERED: i32 = 0x7eed_0bad;
/// The stack the startup code allocates for a handler: amiga-link's default.
const HANDLER_STACK: u32 = 256 * 1024;
/// The volume probehandler's `run` handler adds.
const VOLUME: &CStr = c"HProbe";
/// How long a handler has to answer a packet: ten seconds, in ticks.
const REPLY_TICKS: u32 = 500;
/// The most code addresses a stuck handler's stack is searched for.
const STACK_ADDRESSES: usize = 16;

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
    let checks: [(&str, Check); 8] = [("serve stop", serve_stops), ("serve panic", serve_panics), ("run panic", run_panics),
        ("start without memory", starved_start), ("shared image", shared_image),
        ("restart of a unit with no handler name", unnamed_restart), ("second mount with an image", second_mount),
        ("sys stop", sys_stops)];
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
    process: *mut t::Process,
    /// Leaked: a handler that does not end may still read it. The handler
    /// writes it, so it is only read through the pointer.
    node: *mut Node,
    /// The loaded image.
    segment: t::BPTR,
    /// Each hunk of the loaded image: where its contents start and end.
    hunks: Vec<(u32, u32)>,
    /// Bytes of the loaded image.
    image: u32,
    /// Free memory before the image was loaded.
    before: u32,
    /// What the process said, once started, about unloading its image.
    unload: String,
}

impl Handler {
    /// Loads `path`, starts it as process `name` from a node that holds the
    /// image, as a mount's does, and sends `ACTION_STARTUP`.
    fn start(dos: &Dos, path: &str, name: &'static CStr) -> Result<Self, String> {
        let mut handler = Self::load(dos, path, name)?;
        handler.launch()?;
        Ok(handler)
    }

    /// Loads `path` into a node of its own, as a mount does, without
    /// starting it. The image is handed to the handler, which has DOS unload
    /// it when its process ends.
    fn load(dos: &Dos, path: &str, name: &'static CStr) -> Result<Self, String> {
        let base = dos.raw();
        let path = CString::new(path).map_err(|_| "path contains NUL".to_string())?;
        // SAFETY: AvailMem only reads the memory lists.
        let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        // SAFETY: the name is NUL-terminated.
        let segment = unsafe { dos::LoadSeg(base, path.as_ptr().cast()) };
        if segment.is_null() {
            return Err(format!("LoadSeg {path:?}"));
        }
        let hunks = hunks(segment);
        // Each hunk's memory also holds its size and the link to the next.
        let image = hunks.iter().map(|(start, end)| end - start + 8).sum();
        Ok(Self { dos: base, name, port: ptr::null_mut(), process: ptr::null_mut(), node: node(segment), segment, hunks, image,
            before, unload: String::new() })
    }

    /// A second unit, process `name`, bound to this one's image, as two
    /// units mounted from one `FileSystem.resource` entry are, or a mount
    /// that reuses a live handler's segments.
    fn share(&self, name: &'static CStr) -> Self {
        Self { dos: self.dos, name, port: ptr::null_mut(), process: ptr::null_mut(), node: node(self.segment),
            segment: self.segment, hunks: self.hunks.clone(), image: self.image, before: self.before, unload: String::new() }
    }

    /// Starts a process from the node's image and sends it `ACTION_STARTUP`:
    /// what it answered.
    fn begin(&mut self) -> Result<(i32, i32), String> {
        // SAFETY: CreateProc takes the live segment and starts a DOS process.
        let port = unsafe { dos::CreateProc(self.dos, self.name.as_ptr().cast(), 0, self.segment, 8192) };
        if port.is_null() {
            return Err("CreateProc".into());
        }
        self.port = port;
        // SAFETY: CreateProc returns the port inside the new Process.
        self.process = unsafe { port.byte_sub(offset_of!(t::Process, pr_MsgPort)) }.cast::<t::Process>();
        self.send(t::ACTION_STARTUP as i32, [0, 0, (self.node as usize >> 2) as i32])
    }

    /// [`Self::begin`], which must start the handler: the node points at it.
    fn launch(&mut self) -> Result<(), String> {
        let (started, error) = self.begin()?;
        if started == 0 || self.task() != self.port {
            return Err(format!("startup {started} {error}, node task {:?}, port {:?}", self.task(), self.port));
        }
        // SAFETY: the process is waiting for packets, so it and its segment
        // array are live; Forbid keeps it so while they are read.
        unsafe {
            exec::Forbid(exec_base());
            let flags = (*self.process).pr_Flags;
            let array = (((*self.process).pr_SegList.0 as u32) << 2) as usize as *const i32;
            let (count, program) = (*array, *array.add(3));
            exec::Permit(exec_base());
            self.unload = format!("pr_Flags {flags:#x}, segment array entry 0 {count}, entry 3 {program:#x}, image {:#x}",
                self.segment.0);
        }
        Ok(())
    }

    /// The handler DOS started for listed device `node`.
    fn adopt(dos: &Dos, node: *mut t::DosList) -> Result<Self, String> {
        // SAFETY: Forbid keeps the process, its name, and its segment array
        // from going while they are read.
        let (port, process, name, segment) = unsafe {
            exec::Forbid(exec_base());
            let port = (*node).dol_Task;
            if port.is_null() {
                exec::Permit(exec_base());
                return Err("no handler serves the unit".into());
            }
            let process = port.byte_sub(offset_of!(t::Process, pr_MsgPort)).cast::<t::Process>();
            let name = CStr::from_ptr((*process).pr_Task.tc_Node.ln_Name.cast()).to_owned();
            let segment = started_from(process);
            exec::Permit(exec_base());
            (port, process, name, segment)
        };
        let hunks = hunks(segment);
        let image = hunks.iter().map(|(start, end)| end - start + 8).sum();
        // SAFETY: as in `load`.
        let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        Ok(Self { dos: dos.raw(), name: Box::leak(name.into_boxed_c_str()), port, process, node: node.cast(), segment, hunks,
            image, before, unload: String::new() })
    }

    /// Whether the process is still there.
    fn alive(&self) -> bool {
        // SAFETY: FindTask only compares names.
        unsafe { exec::FindTask(exec_base(), self.name.as_ptr().cast()) == self.process.cast() }
    }

    /// The port the node points at.
    fn task(&self) -> *mut t::MsgPort {
        // SAFETY: the handler writes the field only while the probe waits on it.
        unsafe { ptr::read_volatile(&raw const (*self.node).0.dol_Task) }
    }

    /// Sends a packet and waits up to ten seconds for its `(Res1, Res2)`.
    fn send(&self, action: i32, arguments: [i32; 3]) -> Result<(i32, i32), String> {
        let (base, exec) = (self.dos, exec_base());
        // SAFETY: the arguments are what each action sent here takes. The
        // packet and its reply port are freed only once the reply is back.
        unsafe {
            let replies = exec::CreateMsgPort(exec);
            let packet = dos::AllocDosObject(base, t::DOS_STDPKT, ptr::null()).cast::<t::DosPacket>();
            if replies.is_null() || packet.is_null() {
                if !packet.is_null() {
                    dos::FreeDosObject(base, t::DOS_STDPKT, packet.cast());
                }
                if !replies.is_null() {
                    exec::DeleteMsgPort(exec, replies);
                }
                return Err("no memory for a packet".into());
            }
            (*packet).dp_Type = action;
            ((*packet).dp_Arg1, (*packet).dp_Arg2, (*packet).dp_Arg3) = (arguments[0], arguments[1], arguments[2]);
            ((*packet).dp_Res1, (*packet).dp_Res2) = (UNANSWERED, UNANSWERED);
            dos::SendPkt(base, packet, self.port, replies);
            let mut waited = 0;
            while exec::GetMsg(exec, replies).is_null() {
                if waited == REPLY_TICKS {
                    // Both stay allocated: the handler may still reply.
                    return Err(format!("no reply to packet {action:#x} after {} s: {}", REPLY_TICKS / 50, self.stuck(packet)));
                }
                dos::Delay(base, 5);
                waited += 5;
            }
            let answer = ((*packet).dp_Res1, (*packet).dp_Res2);
            dos::FreeDosObject(base, t::DOS_STDPKT, packet.cast());
            exec::DeleteMsgPort(exec, replies);
            if answer == (UNANSWERED, UNANSWERED) {
                return Err(format!("packet {action:#x} came back without results: replied as a message, not a packet"));
            }
            Ok(answer)
        }
    }

    /// What the process is doing while `packet` goes unanswered: its state,
    /// the signals it waits for and has, its Forbid count, whether the
    /// packet still waits at its port, and the image addresses on its stack,
    /// as hunk and offset, newest first, to look up in the image's symbols.
    fn stuck(&self, packet: *mut t::DosPacket) -> String {
        let mut addresses = [0u32; STACK_ADDRESSES];
        let mut found = 0;
        let exec = exec_base();
        // SAFETY: Forbid keeps the process from running or ending while it
        // is read; its stack lies between the saved stack pointer and the
        // top exec keeps for it. Nothing here allocates or waits.
        let (alive, state, waits, signals, forbid, queued) = unsafe {
            exec::Forbid(exec);
            let alive = exec::FindTask(exec, self.name.as_ptr().cast()) == self.process.cast();
            let mut facts = (alive, 0, 0, 0, 0, false);
            if alive {
                let task = &raw const (*self.process).pr_Task;
                facts = (true, (*task).tc_State, (*task).tc_SigWait, (*task).tc_SigRecvd, (*task).tc_TDNestCnt, false);
                let list = &raw const (*self.port).mp_MsgList;
                let mut node = (*list).lh_Head;
                while !(*node).ln_Succ.is_null() {
                    facts.5 |= node.cast() == (*packet).dp_Link;
                    node = (*node).ln_Succ;
                }
                let (mut at, top) = ((*task).tc_SPReg as usize, (*task).tc_SPUpper as usize);
                while at + 4 <= top && found < STACK_ADDRESSES && at < (*task).tc_SPReg as usize + 16384 {
                    let value = ptr::read_unaligned(at as *const u32);
                    if value & 1 == 0 && self.hunks.iter().any(|&(start, end)| (start..end).contains(&value)) {
                        addresses[found] = value;
                        found += 1;
                    }
                    at += 2;
                }
            }
            exec::Permit(exec);
            facts
        };
        if !alive {
            return format!("process gone, node task {:?}", self.task());
        }
        let mut text = format!("state {state}, waits for {waits:#x}, has {signals:#x}, Forbid count {forbid}, packet {}, node task {:?}, stack",
            if queued { "still queued" } else { "taken" }, self.task());
        for &address in &addresses[..found] {
            if let Some((hunk, (start, _))) = self.hunks.iter().enumerate().find(|(_, (start, end))| (*start..*end).contains(&address)) {
                let _ = write!(text, " {hunk}+{:#x}", address - start);
            }
        }
        text
    }

    /// Waits up to ten seconds for the process to end, then checks that its
    /// image was unloaded with it: less than half of it is still missing
    /// from free memory.
    fn ended(&self) -> Result<(), String> {
        self.gone()?;
        // SAFETY: as in `load`.
        let after = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        let kept = self.before.saturating_sub(after);
        if kept >= self.image / 2 {
            return Err(format!("image still loaded: {kept} bytes not given back (free {} before, {after} after; image {} bytes; {})",
                self.before, self.image, self.unload));
        }
        Ok(())
    }

    /// Waits up to ten seconds for the process to end.
    fn gone(&self) -> Result<(), String> {
        gone(self.dos, self.name)
    }
}

/// Waits up to ten seconds until no task is named `name`.
fn gone(dos: dos::Base, name: &CStr) -> Result<(), String> {
    let mut waits = 0;
    // SAFETY: FindTask only compares names.
    while !unsafe { exec::FindTask(exec_base(), name.as_ptr().cast()) }.is_null() {
        if waits == 200 {
            return Err(format!("process {name:?} still running after 10 s"));
        }
        // SAFETY: Delay has no preconditions.
        unsafe { dos::Delay(dos, 5) };
        waits += 1;
    }
    Ok(())
}

/// A node of the probe's that holds `segment`, as a device's does.
fn node(segment: t::BPTR) -> *mut Node {
    // SAFETY: an all-zero DosList is a node with nothing set.
    let node: *mut Node = Box::leak(Box::new(Node(unsafe { core::mem::zeroed() })));
    // SAFETY: the node is the probe's; the handler variant is the one a device
    // uses. Like a mount file's node, it names the file DOS loads the code
    // from; a BSTR is a BPTR, and the name four-byte aligned.
    unsafe {
        let handler = &mut (*node).0.dol_misc.dol_handler;
        handler.dol_SegList = segment;
        handler.dol_Handler = t::BSTR((&raw const HANDLER_FILE as usize >> 2) as _);
    }
    node
}

/// `L:probehandler` as a BSTR: the handler file a probe node names.
#[repr(C, align(4))]
struct HandlerFile([u8; 15]);
static HANDLER_FILE: HandlerFile = HandlerFile(*b"\x0eL:probehandler");

/// Whether any of `hunks` lies in memory exec holds as free.
fn freed(hunks: &[(u32, u32)]) -> bool {
    let exec = exec_base();
    // SAFETY: Forbid keeps the memory lists from changing while they are
    // walked; nothing here allocates.
    unsafe {
        exec::Forbid(exec);
        let mut found = false;
        let mut header = (*exec).MemList.lh_Head.cast::<t::MemHeader>();
        while !found && !(*header).mh_Node.ln_Succ.is_null() {
            let mut chunk = (*header).mh_First;
            while !found && !chunk.is_null() {
                let (start, end) = (chunk as u32, chunk as u32 + (*chunk).mc_Bytes);
                found = hunks.iter().any(|&(first, last)| first < end && start < last);
                chunk = (*chunk).mc_Next;
            }
            header = (*header).mh_Node.ln_Succ.cast();
        }
        exec::Permit(exec);
        found
    }
}

/// Takes memory until no free block holds `bytes`, leaving the smaller
/// blocks to everything else, and gives what it took to `taken`. Each block
/// taken leaves less than `bytes / 2` of the one it came from. Nothing is
/// taken beyond `taken`'s capacity, so it does not grow while memory is short.
fn starve(bytes: u32, taken: &mut Vec<(t::APTR, u32)>) {
    let exec = exec_base();
    while taken.len() < taken.capacity() {
        // SAFETY: AvailMem and AllocMem have no preconditions; each block is
        // given back by `feed`.
        unsafe {
            let largest = exec::AvailMem(exec, t::MEMF_ANY | t::MEMF_LARGEST);
            if largest < bytes {
                return;
            }
            let size = largest - bytes / 2;
            let block = exec::AllocMem(exec, size, t::MEMF_ANY);
            if block.is_null() {
                return;
            }
            taken.push((block, size));
        }
    }
}

/// Gives back what [`starve`] took.
fn feed(taken: &mut Vec<(t::APTR, u32)>) {
    for (block, size) in taken.drain(..) {
        // SAFETY: AllocMem gave the block at this size.
        unsafe { exec::FreeMem(exec_base(), block, size) };
    }
}

/// Where each hunk of a loaded image starts and ends. A hunk's memory holds
/// its size, the BPTR to the next hunk, then its contents.
fn hunks(mut segment: t::BPTR) -> Vec<(u32, u32)> {
    let mut hunks = Vec::new();
    while !segment.is_null() {
        let at = (segment.0 as u32) << 2;
        // SAFETY: LoadSeg made the segment list.
        unsafe {
            hunks.push((at + 4, at - 4 + *((at - 4) as usize as *const u32)));
            segment = t::BPTR(*(at as usize as *const i32));
        }
    }
    hunks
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
    let (unknown, error) = handler.send(UNKNOWN, [0; 3])?;
    if unknown != 0 || error != NOT_KNOWN {
        return Err(format!("unknown {unknown} {error}"));
    }
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3])?;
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
    let (result, error) = handler.send(UNKNOWN, [0; 3])?;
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
        let (mut replied, mut waited) = (0, 0);
        while replied < 2 {
            while !exec::GetMsg(exec_base(), replies).is_null() {
                replied += 1;
            }
            if replied < 2 && waited == REPLY_TICKS {
                // The packets stay allocated: the handler may still reply.
                return Err(format!("{replied} of 2 replies after {} s: {}", REPLY_TICKS / 50, handler.stuck(die)));
            }
            dos::Delay(base, 5);
            waited += 5;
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
    let (lock, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0; 3])?;
    if lock != RAW_LOCK {
        return Err(format!("lock answered {lock} {error}, not {RAW_LOCK}"));
    }
    let (result, error) = handler.send(PANIC, [0; 3])?;
    if (result, error) != (0, REFUSED) {
        return Err(format!("panicking packet answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(UNKNOWN, [0; 3])?;
    if (result, error) != (0, REFUSED) {
        return Err(format!("packet after the panic answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(t::ACTION_FREE_LOCK as i32, [lock, 0, 0])?;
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
    let (lock, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, root.bptr(), shared])?;
    if lock == 0 {
        return Err(format!("root lock failed with {error}"));
    }
    let (result, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, panic.bptr(), shared])?;
    if (result, error) != (0, REFUSED) {
        return Err(format!("panicking lock answered {result} {error}, not 0 {REFUSED}"));
    }
    // SAFETY: the lock's memory stays the handler's until it is freed.
    let owner = unsafe { (*(((lock as u32) << 2) as usize as *const t::FileLock)).fl_Task };
    if owner != handler.port {
        return Err(format!("held lock's fl_Task is {owner:?}, not the handler's port {:?}", handler.port));
    }
    let (result, error) = handler.send(t::ACTION_LOCATE_OBJECT as i32, [0, root.bptr(), shared])?;
    if (result, error) != (0, REFUSED) {
        return Err(format!("lock after the panic answered {result} {error}, not 0 {REFUSED}"));
    }
    let (result, error) = handler.send(t::ACTION_FREE_LOCK as i32, [lock, 0, 0])?;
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

/// A handler started while no free block holds its stack refuses
/// `ACTION_STARTUP` with `ERROR_NO_FREE_STORE` and ends. It never ran, so
/// its image starts once memory is back, and serves and stops as usual.
fn starved_start(dos: &Dos, path: &str) -> Result<(), String> {
    let mut handler = Handler::load(dos, path, c"serve starved")?;
    let mut taken = Vec::with_capacity(64);
    starve(HANDLER_STACK, &mut taken);
    let answer = handler.begin();
    feed(&mut taken);
    let (result, error) = answer?;
    if (result, error) != (0, NO_MEMORY) {
        return Err(format!("start without memory for its stack answered {result} {error}, not 0 {NO_MEMORY}"));
    }
    handler.gone()?;
    handler.launch().map_err(|message| format!("start once memory was back: {message}"))?;
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3])?;
    if stopped == 0 {
        return Err(format!("stop {stopped} {error}"));
    }
    handler.ended()
}

/// Two units bound to one loaded image: the first serves; the second, which
/// would run on the first's statics, refuses `ACTION_STARTUP` with
/// `ERROR_OBJECT_IN_USE` and ends. The first then serves and stops as usual,
/// and its image is unloaded once it has ended, not before.
fn shared_image(dos: &Dos, path: &str) -> Result<(), String> {
    let first = Handler::start(dos, path, c"serve shared 1")?;
    let mut second = first.share(c"serve shared 2");
    let (result, error) = second.begin()?;
    if result != 0 {
        // Two processes run on one image's statics. When the second ends,
        // DOS may unload the image the first still runs; the first is left
        // alone from here on, since its code may be gone.
        // SAFETY: the process answered its startup, so it is live; Forbid
        // keeps it so while its flags are read.
        let flags = unsafe {
            exec::Forbid(exec_base());
            let flags = (*second.process).pr_Flags;
            exec::Permit(exec_base());
            flags
        };
        let unloads = if flags & t::PRF_FREESEGLIST as i32 != 0 { "unloads" } else { "keeps" };
        let died = second.send(t::ACTION_DIE as i32, [0; 3]).map_or_else(|message| message, |(result, error)| format!("{result} {error}"));
        let ended = if second.gone().is_ok() { "ended" } else { "did not end" };
        let first_state = if first.alive() { "still runs" } else { "is gone" };
        let image = if freed(&first.hunks) { "is free memory" } else { "is still loaded" };
        return Err(format!("a second start from one loaded image answered {result} {error}, so two handlers ran on its \
            statics; the second's end {unloads} the image (pr_Flags {flags:#x}); it answered ACTION_DIE with {died} and \
            {ended}; the first {first_state}; the image {image}"));
    }
    if error != IN_USE {
        return Err(format!("second start from one loaded image answered {result} {error}, not 0 {IN_USE}"));
    }
    second.gone()?;
    if freed(&first.hunks) {
        return Err("the refused start unloaded the image the first handler runs".into());
    }
    let (result, error) = first.send(UNKNOWN, [0; 3])?;
    if (result, error) != (0, NOT_KNOWN) {
        return Err(format!("first handler answered unknown with {result} {error}, not 0 {NOT_KNOWN}"));
    }
    let (stopped, error) = first.send(t::ACTION_DIE as i32, [0; 3])?;
    if stopped == 0 {
        return Err(format!("stop {stopped} {error}"));
    }
    first.ended()
}

/// The segment list DOS started `process` from: entry 3 of its array.
///
/// # Safety
/// `process` must be a live DOS process.
unsafe fn started_from(process: *mut t::Process) -> t::BPTR {
    // SAFETY: every process DOS starts has entry 3 (see amiga_core::handler).
    unsafe { *((((*process).pr_SegList.0 as u32) << 2) as usize as *const t::BPTR).add(3) }
}

/// A double-density floppy's DosEnvec, with DosType `dos_type`.
fn floppy(dos_type: u32) -> [u32; 17] {
    [16, 128, 0, 2, 1, 11, 2, 0, 0, 0, 79, 5, t::MEMF_PUBLIC | t::MEMF_CHIP, 0x0020_0000, 0x7fff_fffe, 0, dos_type]
}

/// A DosType no filesystem in the ROM or `FileSystem.resource` has.
const PROBE_FS: u32 = 0x4e4f_5654;

/// Mounts `name` as `mount_default_filesystem` does a partition, with the
/// image at `path` as its handler: a node with no `dn_Handler`, on the
/// diskless floppy unit 0 so that no other filesystem started there can
/// harm a disk. Returns the listed node and the handler DOS started.
fn mount_probe(dos: &Dos, path: &str, name: &CStr) -> Result<(*mut t::DosList, Handler), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("read {path}: {error}"))?;
    let image = HandlerImage { bytes: &bytes, global_vec: u32::MAX, stack: 8192, priority: 0 };
    let spec = MountSpec { name, driver: c"trackdisk.device", unit: 0, env: floppy(PROBE_FS), image: Some(image) };
    // A start DOS cannot make may ask the user; nobody would answer.
    amiga_sys::dos::without_requesters(|| mount_default_filesystem(dos, &spec))
        .map_err(|error| format!("mount {name:?}: {error}"))?;
    let node = device(dos.raw(), name).ok_or_else(|| format!("{name:?} not in the DOS list"))?;
    Ok((node, Handler::adopt(dos, node)?))
}

/// The listed device `name`.
fn device(dos: dos::Base, name: &CStr) -> Option<*mut t::DosList> {
    let flags = t::LDF_DEVICES | t::LDF_READ;
    // SAFETY: the list is read under its lock; the name is NUL-terminated.
    // DOS keeps a device node's memory until reboot.
    unsafe {
        let list = dos::LockDosList(dos, flags);
        let node = dos::FindDosEntry(dos, list, name.as_ptr().cast(), t::LDF_DEVICES);
        dos::UnLockDosList(dos, flags);
        (!node.is_null()).then_some(node)
    }
}

/// Takes `name` out of the DOS list and unloads the image its node still
/// holds, once nothing runs from it.
fn unmount_probe(dos: &Dos, name: &CStr, node: *mut t::DosList) {
    let _ = remove_dos_node(dos, name);
    // SAFETY: the node is out of the list, and no process runs its image.
    unsafe {
        let image = core::mem::replace(&mut (*node).dol_misc.dol_handler.dol_SegList, t::BPTR(0));
        if !image.is_null() {
            dos::UnLoadSeg(dos.raw(), image);
        }
    }
}

/// A unit whose node names no handler to load (`dn_Handler` zero), as a
/// partition from an RDB or `mount_default_filesystem` has: once its
/// handler has stopped, the node must still hold the image. With no code at
/// all, `AddBootNode`'s Autodoc gives a node "the standard dos file
/// handler", which would take the partition for its own (DOS 47 fails such
/// a start with `ERROR_DEVICE_NOT_MOUNTED`). The next request runs the image
/// again, which refuses with `ERROR_OBJECT_IN_USE`, and it stays loaded.
fn unnamed_restart(dos: &Dos, path: &str) -> Result<(), String> {
    const NAME: &CStr = c"HPA";
    let base = dos.raw();
    let (node, handler) = mount_probe(dos, path, NAME)?;
    // SAFETY: DOS keeps the node's memory until reboot.
    let named = unsafe { (*node.cast::<t::DeviceNode>()).dn_Handler };
    if !named.is_null() {
        return Err(format!("the mount's node names a handler ({named:?}): it should not"));
    }
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3])?;
    if stopped == 0 {
        return Err(format!("stop {stopped} {error}"));
    }
    handler.gone()?;
    // SAFETY: DOS keeps the node's memory until reboot.
    let kept = unsafe { (*node).dol_misc.dol_handler.dol_SegList };
    if kept.is_null() {
        let _ = remove_dos_node(dos, NAME);
        return Err("the stopped handler left its node with no code: DOS may start its standard file handler there".into());
    }
    // SAFETY: GetDeviceProc is paired with FreeDeviceProc; the name is
    // NUL-terminated. A failed start may ask the user; nobody would answer.
    let (port, error) = amiga_sys::dos::without_requesters(|| unsafe {
        let process = dos::GetDeviceProc(base, c"HPA:".as_ptr().cast(), ptr::null_mut());
        if process.is_null() {
            (ptr::null_mut(), dos::IoErr(base))
        } else {
            let port = (*process).dvp_Port;
            dos::FreeDeviceProc(base, process);
            (port, 0)
        }
    });
    if !port.is_null() {
        // SAFETY: the port is a running handler's; Forbid keeps it so. The
        // root node is DOS's.
        let (segment, default) = unsafe {
            exec::Forbid(exec_base());
            let segment = started_from(port.byte_sub(offset_of!(t::Process, pr_MsgPort)).cast());
            exec::Permit(exec_base());
            (segment, (*(*base.cast::<t::DosLibrary>()).dl_Root).rn_FileHandlerSegment)
        };
        let _ = remove_dos_node(dos, NAME);
        let which = if segment == default {
            "DOS's default filesystem (rn_FileHandlerSegment)"
        } else if segment == handler.segment {
            "the handler's image again"
        } else {
            "another image"
        };
        return Err(format!("the unit started again from {:#x}, {which}; its handler's image was {:#x}", segment.0, handler.segment.0));
    }
    // The refused start's process may still be leaving the image's code.
    handler.gone()?;
    if freed(&handler.hunks) {
        let _ = remove_dos_node(dos, NAME);
        return Err("the image was unloaded while the unit's node still held it".into());
    }
    unmount_probe(dos, NAME, node);
    if error != IN_USE {
        return Err(format!("the restart failed with {error}, not {IN_USE}"));
    }
    Ok(())
}

/// Stops the handler of mounted unit `name` and unmounts it.
fn stop_probe(dos: &Dos, name: &CStr, node: *mut t::DosList, handler: &Handler) -> Result<(), String> {
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3])?;
    if stopped == 0 {
        return Err(format!("stop {name:?}: {stopped} {error}"));
    }
    handler.gone()?;
    unmount_probe(dos, name, node);
    Ok(())
}

/// A second unit of a filesystem that already runs, mounted with an image
/// of its own: the mount loads that image rather than share the running
/// unit's code, whose startup refuses a second start.
fn second_mount(dos: &Dos, path: &str) -> Result<(), String> {
    const FIRST: &CStr = c"HPB";
    const SECOND: &CStr = c"HPC";
    let (first_node, first) = mount_probe(dos, path, FIRST)?;
    let outcome = match mount_probe(dos, path, SECOND) {
        Ok((_, second)) if second.segment == first.segment => {
            // The first's unmount unloads the image they share.
            let _ = second.send(t::ACTION_DIE as i32, [0; 3]);
            let _ = second.gone();
            let _ = remove_dos_node(dos, SECOND);
            Err("the second unit runs the first's image".to_string())
        }
        Ok((node, second)) => stop_probe(dos, SECOND, node, &second),
        Err(error) => {
            // The failed unit's node shares the first's image: no unload, and
            // the starts it refused must be gone before the first's goes.
            let _ = remove_dos_node(dos, SECOND);
            gone(dos.raw(), SECOND).and(Err(error))
        }
    };
    stop_probe(dos, FIRST, first_node, &first).and(outcome)
}

/// A handler on `amiga_sys` alone, which takes `ACTION_STARTUP` with
/// `take_startup_packet`, ends once it has answered `ACTION_DIE`. Had it
/// taken the packet with `WaitPkt`, its startup code would wait at the
/// program's end for a startup packet that never comes.
fn sys_stops(dos: &Dos, path: &str) -> Result<(), String> {
    let handler = Handler::start(dos, path, c"sys stop")?;
    let (stopped, error) = handler.send(t::ACTION_DIE as i32, [0; 3])?;
    if stopped == 0 {
        return Err(format!("stop {stopped} {error}"));
    }
    handler.gone()?;
    // SAFETY: no process runs the image now, and nothing told DOS to
    // unload it.
    unsafe { dos::UnLoadSeg(dos.raw(), handler.segment) };
    Ok(())
}
