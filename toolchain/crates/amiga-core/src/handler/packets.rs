//! The packet loop behind `#[amiga_handler]`: startup, volume node, locks,
//! open files, BCPL conversion, and shutdown.

use super::HandlerError;
use super::fs::{self, Date, Entry, Error, FileSystem, OpenMode};
use crate::{Dos, baddr, is_ram};
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use amiga_sys::exit::Tracked;
use amiga_sys::{dos, exec, exec_base, types as t};
use core::{mem, ptr, slice};

const READ: u32 = t::ACTION_READ as u32;
const WRITE: u32 = t::ACTION_WRITE as u32;
const VOLUMES_WRITE: u32 = t::LDF_VOLUMES | t::LDF_WRITE;

impl Date {
    /// The current date and time from the system clock.
    pub fn now() -> Self {
        let Some(dos) = Dos::startup() else { return Self::default() };
        let mut stamp = t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 };
        // SAFETY: DateStamp fills the structure it is given.
        unsafe { dos::DateStamp(dos.raw(), &mut stamp) };
        from_stamp(&stamp)
    }
}

fn from_stamp(stamp: &t::DateStamp) -> Date {
    Date { days: stamp.ds_Days as u32, minutes: stamp.ds_Minute as u32, ticks: stamp.ds_Tick as u32 }
}

/// A lock this handler gave out. DOS holds the BPTR to `raw`.
#[repr(C, align(4))]
struct Lock {
    raw: t::FileLock,
    path: String,
    exclusive: bool,
    /// Snapshot for `ExNext`, taken when a listing starts, so that deleting
    /// entries while listing does not skip any.
    listing: Vec<Entry>,
}

struct Open<F> {
    file: F,
    path: String,
    position: u32,
    exclusive: bool,
}

/// What DOS and a handler's clients hold of its process: the port that the
/// device and volume nodes point at, the volume node, the locks and files
/// given out, and the packet being answered. It is listed with
/// [`amiga_sys::exit`], so however the program ends while it serves (a
/// panic, `process::exit`, a CPU exception) its drop stops serving as
/// [`Served::close`] says: no client is left waiting on a process that has
/// gone, or holding a lock whose memory was freed.
pub(super) struct Served<File: 'static> {
    dos: dos::Base,
    port: *mut t::MsgPort,
    /// The mount's device node.
    node: *mut t::DosList,
    /// The volume node, or null. Locks point at it, so it is freed only
    /// once none is left.
    volume: *mut t::DosList,
    /// Whether `volume` is in the DOS list.
    added: bool,
    locks: Vec<Box<Lock>>,
    files: Vec<Option<Open<File>>>,
    /// The packet being answered, or null.
    pub(super) packet: *mut t::DosPacket,
    /// A [`super::serve`] handler: which locks and files its callback gave
    /// out is not known.
    raw: bool,
    closed: bool,
}

impl<File: 'static> Served<File> {
    pub(super) fn new(dos: dos::Base, port: *mut t::MsgPort, node: *mut t::DosList, raw: bool) -> Self {
        Self {
            dos, port, node, volume: ptr::null_mut(), added: false, locks: Vec::new(), files: Vec::new(),
            packet: ptr::null_mut(), raw, closed: false,
        }
    }

    /// Answers the packet in flight.
    pub(super) unsafe fn reply(&mut self, result: i32, error: i32) {
        let packet = mem::replace(&mut self.packet, ptr::null_mut());
        // SAFETY: the packet came from this process's port and is replied once.
        unsafe { dos::ReplyPkt(self.dos, packet, result, error) };
    }

    fn holds(&self) -> bool {
        !self.locks.is_empty() || self.files.iter().any(Option::is_some)
    }

    fn lock_index(&self, lock: i32) -> Result<usize, Error> {
        let address = (lock as u32) << 2;
        self.locks.iter().position(|held| ptr::addr_of!(**held) as u32 == address).ok_or(Error::INVALID_LOCK)
    }

    /// The slot of open file `id` (its `fh_Args`), if it is open.
    fn file(&mut self, id: i32) -> Option<&mut Option<Open<File>>> {
        let slot = usize::try_from(id).ok()?.checked_sub(1)?;
        self.files.get_mut(slot).filter(|slot| slot.is_some())
    }

    /// Answers a packet once serving has stopped: gives back the lock or
    /// file it names, and refuses anything else.
    unsafe fn answer_closed(&mut self, packet: *mut t::DosPacket) {
        // SAFETY: the packet came from this process's port and is replied once.
        let (action, argument) = unsafe { ((*packet).dp_Type as u32, (*packet).dp_Arg1) };
        let given_back = match action {
            t::ACTION_FREE_LOCK => {
                self.raw || argument == 0 || self.lock_index(argument).map(|index| self.locks.swap_remove(index)).is_ok()
            }
            // The program has ended, so the filesystem's code does not run
            // again: the file is forgotten, and its memory goes with the
            // program's.
            t::ACTION_END => self.raw || self.file(argument).map(|slot| mem::forget(slot.take())).is_some(),
            _ => false,
        };
        // SAFETY: as above.
        unsafe {
            if given_back {
                dos::ReplyPkt(self.dos, packet, t::DOSTRUE, 0);
            } else {
                refuse(self.dos, packet);
            }
        }
    }

    /// Stops serving. Under Forbid the device and volume nodes stop pointing
    /// at this process, so that DOS starts a new handler for the next
    /// request, and the packet in flight is answered: accepted, for
    /// `ACTION_DIE`, or refused. The volume leaves the DOS list. Every packet
    /// is then refused but `ACTION_FREE_LOCK` and `ACTION_END`, which give
    /// back what the client held, until nothing is held or queued, and only
    /// then is the volume node, which locks point at, freed. A raw handler
    /// that did not stop on `ACTION_DIE` never gets there. The process ends
    /// inside the Forbid taken last (the startup code keeps it for
    /// handlers), so nothing reaches the port after the last packet is
    /// answered.
    ///
    /// A client that never frees its lock keeps the process waiting for it:
    /// a process that ended would leave the lock pointing at a freed port.
    pub(super) unsafe fn close(&mut self, accept: bool) {
        if mem::replace(&mut self.closed, true) {
            return;
        }
        let (exec, dos, port) = (exec_base(), self.dos, self.port);
        // SAFETY: the nodes are this handler's; DOS reads their task fields
        // under the device list lock or with multitasking off. A queued
        // message is a DOS packet.
        unsafe {
            exec::Forbid(exec);
            if (*self.node).dol_Task == port {
                (*self.node).dol_Task = ptr::null_mut();
            }
            if !self.volume.is_null() {
                (*self.volume).dol_Task = ptr::null_mut();
            }
            if !self.packet.is_null() {
                if accept {
                    self.reply(t::DOSTRUE, 0);
                } else {
                    refuse(dos, mem::replace(&mut self.packet, ptr::null_mut()));
                }
            }
            exec::Permit(exec);
            if self.added {
                lock_list(dos, port, VOLUMES_WRITE, |packet| self.answer_closed(packet));
                dos::RemDosEntry(dos, self.volume);
                dos::UnLockDosList(dos, VOLUMES_WRITE);
                self.added = false;
            }
            let forever = self.raw && !accept;
            loop {
                exec::Forbid(exec);
                let message = exec::GetMsg(exec, port);
                if !message.is_null() {
                    self.answer_closed((*message).mn_Node.ln_Name.cast());
                } else if forever || self.holds() {
                    exec::WaitPort(exec, port);
                } else {
                    break;
                }
                exec::Permit(exec);
            }
            if !self.volume.is_null() {
                dos::FreeDosEntry(dos, self.volume);
                self.volume = ptr::null_mut();
            }
        }
    }
}

impl<File: 'static> Drop for Served<File> {
    /// Stops serving, unless the handler already has: the program ended
    /// while it served, so the packet in flight failed.
    fn drop(&mut self) {
        // SAFETY: the state is this handler's.
        unsafe { self.close(false) }
    }
}

/// Answers a packet that will not be served: -1 for a read, write, or seek,
/// whose failure is -1, otherwise DOSFALSE, with `ERROR_DEVICE_NOT_MOUNTED`.
unsafe fn refuse(dos: dos::Base, packet: *mut t::DosPacket) {
    // SAFETY: the caller passes a live packet that is replied once.
    unsafe {
        let failed = if matches!((*packet).dp_Type as u32, READ | WRITE | t::ACTION_SEEK) { -1 } else { 0 };
        dos::ReplyPkt(dos, packet, failed, t::ERROR_DEVICE_NOT_MOUNTED as i32);
    }
}

/// Locks the DOS list with `flags`. A handler must not wait in
/// `LockDosList`: whoever holds the list may be waiting for its reply. So,
/// as the `AddDosEntry` autodoc says, it answers the packets that arrive
/// between attempts.
unsafe fn lock_list(dos: dos::Base, port: *mut t::MsgPort, flags: u32, mut answer: impl FnMut(*mut t::DosPacket)) {
    // SAFETY: queued messages on the process port are DOS packets.
    unsafe {
        // dos.library before V39.24 returns 1, not NULL, for failure.
        while dos::AttemptLockDosList(dos, flags) as usize <= 1 {
            loop {
                let message = exec::GetMsg(exec_base(), port);
                if message.is_null() {
                    break;
                }
                answer((*message).mn_Node.ln_Name.cast());
            }
            dos::Delay(dos, 1);
        }
    }
}

struct Handler<F: FileSystem> {
    fs: F,
    held: Tracked<Served<F::File>>,
    volume_name: String,
    mounted: Date,
    filesystem: bool,
}

/// Runs a [`FileSystem`] as this process's DOS handler until DOS sends
/// `ACTION_DIE` while no lock or file is open. With a `volume` name it is a
/// filesystem and adds that volume; without, a stream handler that only
/// opens, reads, writes, and closes. `#[amiga_handler]` calls this from the
/// `main` it writes.
///
/// If the program ends while serving, by a panic in a [`FileSystem`]
/// method or otherwise, the packet being answered fails, and the device
/// and volume stop pointing at this process. The process then refuses
/// every packet but `ACTION_FREE_LOCK` and `ACTION_END`, which free that
/// client's lock or close its file, and ends once none is left.
pub fn run<F: FileSystem>(volume: Option<&str>) -> Result<(), HandlerError> {
    let dos = Dos::startup().ok_or(HandlerError::DosUnavailable)?;
    let base = dos.raw();
    // SAFETY: this runs in the DOS process started for the mount entry, so
    // WaitPkt reads its port. The startup packet's node is checked before
    // use and stays valid while the device is mounted. Every packet is in
    // flight in the listed state until it is replied exactly once, after its
    // arguments were last used.
    unsafe {
        let startup = dos::take_startup_packet(base);
        if startup.is_null() {
            return Err(HandlerError::NoStartupPacket);
        }
        let node = baddr::<t::DeviceNode>((*startup).dp_Arg3 as u32);
        let process = exec::FindTask(exec_base(), ptr::null_mut()).cast::<t::Process>();
        if (*startup).dp_Type != t::ACTION_STARTUP as i32 || !is_ram(node) || !is_ram(process) {
            dos::ReplyPkt(base, startup, 0, t::ERROR_OBJECT_WRONG_TYPE as i32);
            return Err(HandlerError::InvalidStartup);
        }
        let port = &raw mut (*process).pr_MsgPort;
        let Ok(mut held) = Tracked::new(Served::new(base, port, node.cast(), false)) else {
            dos::ReplyPkt(base, startup, 0, Error::NO_FREE_STORE.0);
            return Err(HandlerError::Start(Error::NO_FREE_STORE));
        };
        held.packet = startup;
        super::take_image(base, node, process);
        let fs = match F::start(&startup_text((*node).dn_Startup.0 as u32)) {
            Ok(fs) => fs,
            Err(error) => {
                held.reply(0, error.0);
                return Err(HandlerError::Start(error));
            }
        };
        let mut handler = Handler { fs, held, volume_name: String::new(), mounted: Date::now(), filesystem: volume.is_some() };
        if let Some(name) = volume {
            let volume = make_volume(base, name, port);
            if volume.is_null() {
                handler.held.reply(0, Error::NO_FREE_STORE.0);
                return Err(HandlerError::Start(Error::NO_FREE_STORE));
            }
            handler.held.volume = volume;
            handler.volume_name = name.into();
            handler.mounted = from_stamp(&(*volume.cast::<t::DeviceList>()).dl_VolumeDate);
        }
        (*node).dn_Task = port;
        handler.held.reply(t::DOSTRUE, 0);
        // Added only now: DOS may hold the device list while it waits for
        // the startup reply. A volume DOS does not take stays this
        // handler's, freed once no lock points at it.
        if !handler.held.volume.is_null() {
            lock_list(base, port, VOLUMES_WRITE, |packet| {
                if (*packet).dp_Type == t::ACTION_DIE as i32 {
                    dos::ReplyPkt(base, packet, 0, Error::OBJECT_IN_USE.0);
                } else {
                    handler.answer(packet);
                }
            });
            handler.held.added = dos::AddDosEntry(base, handler.held.volume) != 0;
            dos::UnLockDosList(base, VOLUMES_WRITE);
        }
        loop {
            let packet = dos::WaitPkt(base);
            if packet.is_null() {
                continue;
            }
            if (*packet).dp_Type != t::ACTION_DIE as i32 {
                handler.answer(packet);
                continue;
            }
            if handler.held.holds() {
                dos::ReplyPkt(base, packet, 0, Error::OBJECT_IN_USE.0);
                continue;
            }
            // Nothing is open: the filesystem goes, then the handler stops
            // and accepts ACTION_DIE. Packets after it are refused.
            let Handler { fs, mut held, .. } = handler;
            held.packet = packet;
            drop(fs);
            held.close(true);
            return Ok(());
        }
    }
}

/// The mount entry's `Startup`: a BCPL string, its quotes and NUL removed,
/// or a number.
unsafe fn startup_text(startup: u32) -> String {
    let text = baddr::<u8>(startup);
    if startup == 0 {
        return String::new();
    }
    if !is_ram(text) {
        return startup.to_string();
    }
    // SAFETY: Mount stores a string startup value as a BCPL string.
    let text = unsafe { bstr(startup as i32) };
    let text = text.trim_end_matches('\0');
    text.strip_prefix('"').and_then(|text| text.strip_suffix('"')).unwrap_or(text).into()
}

/// Copies a BCPL string argument; zero is an empty string.
unsafe fn bstr(argument: i32) -> String {
    let text = baddr::<u8>(argument as u32);
    if text.is_null() {
        return String::new();
    }
    // SAFETY: DOS passes a BSTR: a length byte, then that many bytes.
    unsafe { fs::from_latin1(slice::from_raw_parts(text.add(1), usize::from(*text))) }
}

unsafe fn make_volume(base: dos::Base, name: &str, port: *mut t::MsgPort) -> *mut t::DosList {
    let mut text = fs::to_latin1(name);
    text.push(0);
    // SAFETY: the name is NUL-terminated; MakeDosEntry copies it.
    unsafe {
        let volume = dos::MakeDosEntry(base, text.as_ptr().cast(), t::DLT_VOLUME as i32);
        if !volume.is_null() {
            let list = volume.cast::<t::DeviceList>();
            (*list).dl_Task = port;
            dos::DateStamp(base, &raw mut (*list).dl_VolumeDate);
            (*list).dl_DiskType = t::ID_DOS_DISK as i32;
        }
        volume
    }
}

/// Stores `text` as a BCPL string in a `FileInfoBlock` field.
fn put_bstr(field: &mut [u8], text: &str, max: usize) {
    let bytes = fs::to_latin1(text);
    let length = bytes.len().min(max).min(field.len() - 1);
    field[0] = length as u8;
    field[1..=length].copy_from_slice(&bytes[..length]);
    if let Some(end) = field.get_mut(length + 1) {
        *end = 0;
    }
}

unsafe fn fill_fib(fib: *mut t::FileInfoBlock, entry: &Entry, key: i32, root: bool) {
    let kind = if root { t::ST_ROOT as i32 } else if entry.directory { t::ST_USERDIR as i32 } else { t::ST_FILE };
    // SAFETY: DOS passes a FileInfoBlock the caller owns until the reply.
    unsafe {
        let fib = &mut *fib;
        fib.fib_DiskKey = key;
        fib.fib_DirEntryType = kind;
        fib.fib_EntryType = kind;
        put_bstr(&mut fib.fib_FileName, &entry.name, fs::MAX_NAME);
        fib.fib_Protection = entry.protection as i32;
        fib.fib_Size = if entry.directory { 0 } else { entry.size as i32 };
        fib.fib_NumBlocks = if entry.directory { 0 } else { entry.size.div_ceil(512) as i32 };
        fib.fib_Date = t::DateStamp {
            ds_Days: entry.date.days as i32, ds_Minute: entry.date.minutes as i32, ds_Tick: entry.date.ticks as i32,
        };
        put_bstr(&mut fib.fib_Comment, &entry.comment, 79);
        fib.fib_OwnerUID = 0;
        fib.fib_OwnerGID = 0;
    }
}

/// A key that is equal for locks on the same object, for programs that
/// compare `fl_Key` instead of asking `SameLock`.
fn key(path: &str) -> i32 {
    fs::fold_case(path).bytes().fold(0x811c_9dc5u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)) as i32
}

impl<F: FileSystem> Handler<F> {
    /// Answers one packet, which is in flight in the listed state until it
    /// is replied.
    unsafe fn answer(&mut self, packet: *mut t::DosPacket) {
        self.held.packet = packet;
        // SAFETY: the packet came from this process's port and is replied once.
        unsafe {
            let p = &*packet;
            let (result, error) = self.handle(p.dp_Type as u32, [p.dp_Arg1, p.dp_Arg2, p.dp_Arg3, p.dp_Arg4]);
            self.held.reply(result, error);
        }
    }

    /// Answers one packet with `(Res1, Res2)`.
    unsafe fn handle(&mut self, action: u32, a: [i32; 4]) -> (i32, i32) {
        // SAFETY: each argument is used as the NDK documents it for the action.
        let reply = unsafe {
            match action {
                t::ACTION_FINDINPUT => self.open(a, OpenMode::Read),
                t::ACTION_FINDOUTPUT => self.open(a, OpenMode::Write),
                t::ACTION_FINDUPDATE => self.open(a, OpenMode::Update),
                READ | WRITE => return self.transfer(a, action == WRITE),
                t::ACTION_END => self.close(a[0]),
                t::ACTION_IS_FILESYSTEM => Ok(if self.filesystem { t::DOSTRUE } else { 0 }),
                t::ACTION_FLUSH => Ok(t::DOSTRUE),
                _ if !self.filesystem => Err(Error::ACTION_NOT_KNOWN),
                t::ACTION_SEEK => self.seek(a),
                t::ACTION_LOCATE_OBJECT => self.path(a[0], a[1]).and_then(|path| {
                    self.examine(&path)?;
                    self.new_lock(path, a[2] == t::EXCLUSIVE_LOCK, None)
                }),
                t::ACTION_FREE_LOCK => self.free_lock(a[0]),
                t::ACTION_COPY_DIR => self.lock_path(a[0]).and_then(|path| self.new_lock(path, false, None)),
                t::ACTION_PARENT => self.lock_path(a[0]).and_then(|path| match fs::parent(&path) {
                    Some(parent) => self.new_lock(parent.into(), false, None),
                    None => Ok(0),
                }),
                t::ACTION_SAME_LOCK => match (self.lock_path(a[0]), self.lock_path(a[1])) {
                    (Ok(first), Ok(second)) => Ok(if fs::same_name(&first, &second) { t::DOSTRUE } else { 0 }),
                    _ => Err(Error::INVALID_LOCK),
                },
                t::ACTION_EXAMINE_OBJECT => self.lock_path(a[0]).and_then(|path| {
                    fill_fib(baddr(a[1] as u32), &self.examine(&path)?, 0, path.is_empty());
                    Ok(t::DOSTRUE)
                }),
                t::ACTION_EXAMINE_NEXT => self.examine_next(a[0], baddr(a[1] as u32)),
                t::ACTION_DELETE_OBJECT => self.path(a[0], a[1]).and_then(|path| {
                    if path.is_empty() {
                        return Err(Error::OBJECT_WRONG_TYPE);
                    }
                    if self.in_use(&path) {
                        return Err(Error::OBJECT_IN_USE);
                    }
                    self.fs.delete(&path).map(|()| t::DOSTRUE)
                }),
                t::ACTION_RENAME_OBJECT => self.rename(a),
                t::ACTION_CREATE_DIR => self.path(a[0], a[1]).and_then(|path| {
                    if path.is_empty() {
                        return Err(Error::OBJECT_EXISTS);
                    }
                    self.fs.create_dir(&path)?;
                    self.new_lock(path, true, None)
                }),
                t::ACTION_SET_PROTECT => self.object(a[1], a[2])
                    .and_then(|path| self.fs.set_protection(&path, a[3] as u32)).map(|()| t::DOSTRUE),
                t::ACTION_SET_DATE => self.object(a[1], a[2]).and_then(|path| {
                    let stamp = a[3] as usize as *const t::DateStamp;
                    if stamp.is_null() {
                        return Err(Error::OBJECT_WRONG_TYPE);
                    }
                    self.fs.set_date(&path, from_stamp(&*stamp)).map(|()| t::DOSTRUE)
                }),
                t::ACTION_DISK_INFO => Ok(self.info(baddr(a[0] as u32))),
                t::ACTION_INFO => self.lock_path(a[0]).map(|_| self.info(baddr(a[1] as u32))),
                t::ACTION_CURRENT_VOLUME => Ok((self.held.volume as u32 >> 2) as i32),
                t::ACTION_INHIBIT => Ok(t::DOSTRUE),
                t::ACTION_FH_FROM_LOCK => self.open_lock(a[0], a[1]),
                t::ACTION_COPY_DIR_FH => self.file(a[0]).map(|open| open.path.clone())
                    .and_then(|path| self.new_lock(path, false, None)),
                t::ACTION_PARENT_FH => self.file(a[0]).map(|open| fs::parent(&open.path).unwrap_or("").into())
                    .and_then(|path| self.new_lock(path, false, None)),
                t::ACTION_EXAMINE_FH => self.file(a[0]).map(|open| open.path.clone()).and_then(|path| {
                    fill_fib(baddr(a[1] as u32), &self.examine(&path)?, 0, false);
                    Ok(t::DOSTRUE)
                }),
                _ => Err(Error::ACTION_NOT_KNOWN),
            }
        };
        match reply {
            Ok(result) => (result, 0),
            Err(error) => (if action == t::ACTION_SEEK { -1 } else { 0 }, error.0),
        }
    }

    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        if path.is_empty() {
            Ok(Entry::directory(&self.volume_name, self.mounted))
        } else {
            self.fs.examine(path)
        }
    }

    /// The path of a lock argument; zero is the root.
    fn lock_path(&self, lock: i32) -> Result<String, Error> {
        if lock == 0 { Ok(String::new()) } else { Ok(self.held.locks[self.held.lock_index(lock)?].path.clone()) }
    }

    /// The path a lock and name argument point to.
    unsafe fn path(&self, lock: i32, name: i32) -> Result<String, Error> {
        // SAFETY: the caller passes a packet's BSTR name argument.
        fs::resolve(&self.lock_path(lock)?, &unsafe { bstr(name) })
    }

    /// Like [`Handler::path`], for an object that is not the root.
    unsafe fn object(&self, lock: i32, name: i32) -> Result<String, Error> {
        // SAFETY: the caller passes a packet's lock and BSTR name arguments.
        let path = unsafe { self.path(lock, name) }?;
        if path.is_empty() { Err(Error::OBJECT_WRONG_TYPE) } else { Ok(path) }
    }

    /// Fails when the access asked for collides with a lock or open file
    /// other than lock `skip`: exclusive with anything, shared with exclusive.
    fn conflict(&self, path: &str, exclusive: bool, skip: Option<usize>) -> Result<(), Error> {
        let locks = self.held.locks.iter().enumerate().filter(|(index, _)| Some(*index) != skip)
            .map(|(_, lock)| (&lock.path, lock.exclusive));
        let files = self.held.files.iter().flatten().map(|open| (&open.path, open.exclusive));
        if locks.chain(files).any(|(other, other_exclusive)| (exclusive || other_exclusive) && fs::same_name(other, path)) {
            Err(Error::OBJECT_IN_USE)
        } else {
            Ok(())
        }
    }

    fn in_use(&self, path: &str) -> bool {
        self.held.locks.iter().map(|lock| &lock.path).chain(self.held.files.iter().flatten().map(|open| &open.path))
            .any(|other| fs::within(other, path))
    }

    fn new_lock(&mut self, path: String, exclusive: bool, skip: Option<usize>) -> Result<i32, Error> {
        self.conflict(&path, exclusive, skip)?;
        let raw = t::FileLock {
            fl_Link: t::BPTR(0),
            fl_Key: key(&path),
            fl_Access: if exclusive { t::EXCLUSIVE_LOCK } else { t::SHARED_LOCK },
            fl_Task: self.held.port,
            fl_Volume: t::BPTR((self.held.volume as u32 >> 2) as _),
        };
        let lock = Box::new(Lock { raw, path, exclusive, listing: Vec::new() });
        let bptr = (ptr::addr_of!(*lock) as u32 >> 2) as i32;
        self.held.locks.push(lock);
        Ok(bptr)
    }

    fn free_lock(&mut self, lock: i32) -> Result<i32, Error> {
        if lock != 0 {
            let index = self.held.lock_index(lock)?;
            self.held.locks.swap_remove(index);
        }
        Ok(t::DOSTRUE)
    }

    unsafe fn examine_next(&mut self, lock: i32, fib: *mut t::FileInfoBlock) -> Result<i32, Error> {
        let index = if lock == 0 { return Err(Error::INVALID_LOCK) } else { self.held.lock_index(lock)? };
        // SAFETY: DOS passes the FileInfoBlock of the previous Examine or ExNext.
        let position = unsafe { (*fib).fib_DiskKey }.max(0) as usize;
        if position == 0 {
            let path = self.held.locks[index].path.clone();
            self.held.locks[index].listing = self.fs.list(&path)?;
        }
        let entry = self.held.locks[index].listing.get(position).ok_or(Error::NO_MORE_ENTRIES)?;
        // SAFETY: as above.
        unsafe { fill_fib(fib, entry, position as i32 + 1, false) };
        Ok(t::DOSTRUE)
    }

    fn file(&mut self, id: i32) -> Result<&mut Open<F::File>, Error> {
        self.held.file(id).and_then(Option::as_mut).ok_or(Error::INVALID_LOCK)
    }

    /// Opens `path` for the file handle `handle`; `skip` is a lock it replaces.
    unsafe fn attach(&mut self, handle: i32, path: String, mode: OpenMode, skip: Option<usize>) -> Result<i32, Error> {
        if self.filesystem {
            if path.is_empty() || self.fs.examine(&path).is_ok_and(|entry| entry.directory) {
                return Err(Error::OBJECT_WRONG_TYPE);
            }
        }
        let exclusive = mode == OpenMode::Write;
        self.conflict(&path, exclusive, skip)?;
        let file = self.fs.open(&path, mode)?;
        let open = Some(Open { file, path, position: 0, exclusive });
        let slot = match self.held.files.iter().position(Option::is_none) {
            Some(slot) => { self.held.files[slot] = open; slot }
            None => { self.held.files.push(open); self.held.files.len() - 1 }
        };
        // SAFETY: DOS passes the FileHandle it is opening; fh_Args comes
        // back as the first argument of every later request on it.
        unsafe { (*baddr::<t::FileHandle>(handle as u32)).fh_Args = slot as i32 + 1 };
        Ok(t::DOSTRUE)
    }

    unsafe fn open(&mut self, a: [i32; 4], mode: OpenMode) -> Result<i32, Error> {
        let path = if self.filesystem {
            // SAFETY: FIND* packets carry a lock and a BSTR name.
            unsafe { self.path(a[1], a[2]) }?
        } else {
            // A stream handler gets the name after the device, unchanged.
            // SAFETY: as above.
            let name = unsafe { bstr(a[2]) };
            name.split_once(':').map_or(name.as_str(), |(_, rest)| rest).into()
        };
        // SAFETY: Arg1 is the FileHandle being opened.
        unsafe { self.attach(a[0], path, mode, None) }
    }

    unsafe fn open_lock(&mut self, handle: i32, lock: i32) -> Result<i32, Error> {
        let index = self.held.lock_index(lock)?;
        let (path, exclusive) = (self.held.locks[index].path.clone(), self.held.locks[index].exclusive);
        let mode = if exclusive { OpenMode::Update } else { OpenMode::Read };
        // SAFETY: Arg1 is the FileHandle being opened.
        unsafe { self.attach(handle, path, mode, Some(index)) }?;
        // On success the file handle takes the lock's place.
        self.held.locks.swap_remove(index);
        Ok(t::DOSTRUE)
    }

    fn close(&mut self, id: i32) -> Result<i32, Error> {
        let open = self.held.file(id).and_then(Option::take).ok_or(Error::INVALID_LOCK)?;
        self.fs.close(open.file).map(|()| t::DOSTRUE)
    }

    /// Reads or writes `Arg3` bytes at `Arg2` until done or the filesystem
    /// stops, as DOS programs expect of a file.
    unsafe fn transfer(&mut self, a: [i32; 4], write: bool) -> (i32, i32) {
        let length = a[2].max(0) as usize;
        let (fs, held) = (&mut self.fs, &mut *self.held);
        let Some(open) = held.file(a[0]).and_then(Option::as_mut) else {
            return (-1, Error::INVALID_LOCK.0);
        };
        if length == 0 {
            return (0, 0);
        }
        // SAFETY: DOS passes a buffer of Arg3 bytes owned by the caller
        // until the reply.
        let buffer = unsafe { slice::from_raw_parts_mut(a[1] as usize as *mut u8, length) };
        let mut done = 0;
        let mut failure = 0;
        while done < length {
            let result = if write {
                fs.write(&mut open.file, open.position, &buffer[done..])
            } else {
                fs.read(&mut open.file, open.position, &mut buffer[done..])
            };
            match result {
                Ok(0) => {
                    if write {
                        failure = Error::DISK_FULL.0;
                    }
                    break;
                }
                Ok(count) => {
                    let count = count.min(length - done);
                    let Some(position) = open.position.checked_add(count as u32) else {
                        failure = Error::OBJECT_TOO_LARGE.0;
                        break;
                    };
                    open.position = position;
                    done += count;
                }
                Err(error) => {
                    failure = error.0;
                    break;
                }
            }
        }
        if done == 0 && failure != 0 { (-1, failure) } else { (done as i32, failure) }
    }

    fn seek(&mut self, a: [i32; 4]) -> Result<i32, Error> {
        let path = self.file(a[0])?.path.clone();
        let size = i64::from(self.fs.examine(&path)?.size);
        let open = self.file(a[0])?;
        let origin = match a[2] {
            t::OFFSET_BEGINNING => 0,
            mode if mode == t::OFFSET_CURRENT as i32 => i64::from(open.position),
            mode if mode == t::OFFSET_END as i32 => size,
            _ => return Err(Error::SEEK_ERROR),
        };
        let target = origin + i64::from(a[1]);
        if !(0..=size).contains(&target) {
            return Err(Error::SEEK_ERROR);
        }
        let old = open.position;
        open.position = target as u32;
        Ok(old as i32)
    }

    unsafe fn rename(&mut self, a: [i32; 4]) -> Result<i32, Error> {
        // SAFETY: RENAME_OBJECT carries two lock and BSTR name pairs.
        let (from, to) = unsafe { (self.object(a[0], a[1])?, self.object(a[2], a[3])?) };
        if fs::within(&to, &from) && !fs::same_name(&to, &from) {
            return Err(Error::OBJECT_IN_USE);
        }
        self.fs.rename(&from, &to)?;
        // Locks and open files follow the object. Case folding keeps byte
        // lengths, so the old prefix ends at `from.len()`.
        let held = &mut *self.held;
        let paths = held.locks.iter_mut().map(|lock| &mut lock.path)
            .chain(held.files.iter_mut().flatten().map(|open| &mut open.path));
        for path in paths {
            if fs::within(path, &from) {
                *path = alloc::format!("{to}{}", &path[from.len()..]);
            }
        }
        Ok(t::DOSTRUE)
    }

    unsafe fn info(&mut self, data: *mut t::InfoData) -> i32 {
        let info = self.fs.info();
        let blocks = info.blocks.max(1);
        let in_use = self.held.holds();
        // SAFETY: DOS passes an InfoData the caller owns until the reply.
        unsafe {
            let data = &mut *data;
            data.id_NumSoftErrors = 0;
            data.id_UnitNumber = 0;
            data.id_DiskState = if info.writable { t::ID_VALIDATED } else { t::ID_WRITE_PROTECTED } as i32;
            data.id_NumBlocks = blocks as i32;
            data.id_NumBlocksUsed = info.used.min(blocks) as i32;
            data.id_BytesPerBlock = if info.block_size == 0 { 512 } else { info.block_size as i32 };
            data.id_DiskType = t::ID_DOS_DISK as i32;
            data.id_VolumeNode = t::BPTR((self.held.volume as u32 >> 2) as _);
            data.id_InUse = if in_use { t::DOSTRUE } else { 0 };
        }
        t::DOSTRUE
    }
}
