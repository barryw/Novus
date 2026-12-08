//! The packet loop behind `#[amiga_handler]`: startup, volume node, locks,
//! open files, BCPL conversion, and shutdown.

use super::HandlerError;
use super::fs::{self, Date, Entry, Error, FileSystem, OpenMode};
use crate::{Dos, baddr, is_ram};
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use amiga_sys::{dos, exec, exec_base, types as t};
use core::{ptr, slice};

const READ: u32 = t::ACTION_READ as u32;
const WRITE: u32 = t::ACTION_WRITE as u32;
const LIST_WRITE: u32 = t::LDF_DEVICES | t::LDF_VOLUMES | t::LDF_WRITE;
/// How long `ACTION_DIE` waits for the device list, in fiftieths of a second.
const STOP_TICKS: u32 = 100;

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

struct Handler<F: FileSystem> {
    fs: F,
    dos: Dos,
    port: *mut t::MsgPort,
    volume: *mut t::DosList,
    volume_name: String,
    mounted: Date,
    filesystem: bool,
    locks: Vec<Box<Lock>>,
    files: Vec<Option<Open<F::File>>>,
}

/// Runs a [`FileSystem`] as this process's DOS handler until DOS sends
/// `ACTION_DIE` while no lock or file is open. With a `volume` name it is a
/// filesystem and adds that volume; without, a stream handler that only
/// opens, reads, writes, and closes. `#[amiga_handler]` calls this from the
/// `main` it writes.
pub fn run<F: FileSystem>(volume: Option<&str>) -> Result<(), HandlerError> {
    let dos = Dos::startup().ok_or(HandlerError::DosUnavailable)?;
    let base = dos.raw();
    // SAFETY: this runs in the DOS process started for the mount entry, so
    // WaitPkt reads its port. The startup packet's node is checked before
    // use and stays valid while the device is mounted. Every packet is
    // replied exactly once, after its arguments were last used.
    unsafe {
        let startup = dos::WaitPkt(base);
        if startup.is_null() {
            return Err(HandlerError::NoStartupPacket);
        }
        let node = baddr::<t::DeviceNode>((*startup).dp_Arg3 as u32);
        let process = exec::FindTask(exec_base(), ptr::null_mut()).cast::<t::Process>();
        if (*startup).dp_Type != t::ACTION_STARTUP as i32 || !is_ram(node) || !is_ram(process) {
            dos::ReplyPkt(base, startup, 0, t::ERROR_OBJECT_WRONG_TYPE as i32);
            return Err(HandlerError::InvalidStartup);
        }
        super::spend_image(node);
        let fs = match F::start(&startup_text((*node).dn_Startup.0 as u32)) {
            Ok(fs) => fs,
            Err(error) => {
                dos::ReplyPkt(base, startup, 0, error.0);
                return Err(HandlerError::Start(error));
            }
        };
        let port = &raw mut (*process).pr_MsgPort;
        let mut handler = Handler {
            fs, dos, port, volume: ptr::null_mut(), volume_name: String::new(), mounted: Date::now(),
            filesystem: volume.is_some(), locks: Vec::new(), files: Vec::new(),
        };
        if let Some(name) = volume {
            handler.volume = make_volume(base, name, port);
            if handler.volume.is_null() {
                dos::ReplyPkt(base, startup, 0, Error::NO_FREE_STORE.0);
                return Err(HandlerError::Start(Error::NO_FREE_STORE));
            }
            handler.volume_name = name.into();
            handler.mounted = from_stamp(&(*handler.volume.cast::<t::DeviceList>()).dl_VolumeDate);
        }
        (*node).dn_Task = port;
        dos::ReplyPkt(base, startup, t::DOSTRUE, 0);
        // Added only now: DOS may hold the device list while it waits for
        // the startup reply.
        if !handler.volume.is_null() {
            handler.lock_list(t::LDF_VOLUMES | t::LDF_WRITE, None);
            let added = dos::AddDosEntry(base, handler.volume) != 0;
            dos::UnLockDosList(base, t::LDF_VOLUMES | t::LDF_WRITE);
            if !added {
                dos::FreeDosEntry(base, handler.volume);
                handler.volume = ptr::null_mut();
            }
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
            let locked = !handler.busy() && handler.lock_list(LIST_WRITE, Some(STOP_TICKS));
            // Packets answered while waiting for the list may have opened something.
            if handler.busy() {
                if locked {
                    dos::UnLockDosList(base, LIST_WRITE);
                }
                dos::ReplyPkt(base, packet, 0, Error::OBJECT_IN_USE.0);
                continue;
            }
            handler.stop(node, packet, locked);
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
    fn busy(&self) -> bool {
        !self.locks.is_empty() || self.files.iter().any(Option::is_some)
    }

    /// Answers one packet.
    unsafe fn answer(&mut self, packet: *mut t::DosPacket) {
        // SAFETY: the packet came from this process's port and is replied once.
        unsafe {
            let p = &*packet;
            let (result, error) = self.handle(p.dp_Type as u32, [p.dp_Arg1, p.dp_Arg2, p.dp_Arg3, p.dp_Arg4]);
            dos::ReplyPkt(self.dos.raw(), packet, result, error);
        }
    }

    /// Write-locks the device list. A handler must not wait in
    /// `LockDosList`: whoever holds the list may be waiting for its reply.
    /// So, as the `AddDosEntry` autodoc says, it answers the packets that
    /// arrive between attempts, refusing `ACTION_DIE`. Gives up after
    /// `ticks` fiftieths of a second, or never with `None`.
    unsafe fn lock_list(&mut self, flags: u32, ticks: Option<u32>) -> bool {
        let base = self.dos.raw();
        let mut waited = 0;
        // SAFETY: queued messages on the process port are DOS packets.
        unsafe {
            loop {
                // dos.library before V39.24 returns 1, not NULL, for failure.
                if dos::AttemptLockDosList(base, flags) as usize > 1 {
                    return true;
                }
                loop {
                    let message = exec::GetMsg(exec_base(), self.port);
                    if message.is_null() {
                        break;
                    }
                    let packet = (*message).mn_Node.ln_Name.cast::<t::DosPacket>();
                    if (*packet).dp_Type == t::ACTION_DIE as i32 {
                        dos::ReplyPkt(base, packet, 0, Error::OBJECT_IN_USE.0);
                    } else {
                        self.answer(packet);
                    }
                }
                if ticks.is_some_and(|limit| waited >= limit) {
                    return false;
                }
                dos::Delay(base, 1);
                waited += 1;
            }
        }
    }

    /// Clears the device's task, removes the volume, answers what is still
    /// queued, and replies to `ACTION_DIE` with multitasking off, so that no
    /// packet reaches the port after the process has ended. `locked` says
    /// whether the device list is write-locked; if it could not be, the
    /// volume stays in the list without a task, as a disk volume does when
    /// its disk is out.
    unsafe fn stop(self, node: *mut t::DeviceNode, die: *mut t::DosPacket, locked: bool) {
        let Handler { fs, dos, port, volume, .. } = self;
        drop(fs);
        let base = dos.raw();
        // SAFETY: the node and volume are this handler's; DOS reads them
        // under the device list lock, or with multitasking off. A queued
        // message is a DOS packet.
        unsafe {
            if locked {
                (*node).dn_Task = ptr::null_mut();
                if !volume.is_null() {
                    dos::RemDosEntry(base, volume);
                }
                dos::UnLockDosList(base, LIST_WRITE);
                if !volume.is_null() {
                    dos::FreeDosEntry(base, volume);
                }
                exec::Forbid(exec_base());
            } else {
                exec::Forbid(exec_base());
                (*node).dn_Task = ptr::null_mut();
                if !volume.is_null() {
                    (*volume).dol_Task = ptr::null_mut();
                }
            }
            loop {
                let message = exec::GetMsg(exec_base(), port);
                if message.is_null() {
                    break;
                }
                let packet = (*message).mn_Node.ln_Name.cast::<t::DosPacket>();
                let failed = if matches!((*packet).dp_Type as u32, READ | WRITE | t::ACTION_SEEK) { -1 } else { 0 };
                dos::ReplyPkt(base, packet, failed, t::ERROR_DEVICE_NOT_MOUNTED as i32);
            }
            dos::ReplyPkt(base, die, t::DOSTRUE, 0);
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
                t::ACTION_CURRENT_VOLUME => Ok((self.volume as u32 >> 2) as i32),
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

    fn lock_index(&self, lock: i32) -> Result<usize, Error> {
        let address = (lock as u32) << 2;
        self.locks.iter().position(|held| ptr::addr_of!(**held) as u32 == address).ok_or(Error::INVALID_LOCK)
    }

    /// The path of a lock argument; zero is the root.
    fn lock_path(&self, lock: i32) -> Result<String, Error> {
        if lock == 0 { Ok(String::new()) } else { Ok(self.locks[self.lock_index(lock)?].path.clone()) }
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
        let locks = self.locks.iter().enumerate().filter(|(index, _)| Some(*index) != skip)
            .map(|(_, lock)| (&lock.path, lock.exclusive));
        let files = self.files.iter().flatten().map(|open| (&open.path, open.exclusive));
        if locks.chain(files).any(|(other, other_exclusive)| (exclusive || other_exclusive) && fs::same_name(other, path)) {
            Err(Error::OBJECT_IN_USE)
        } else {
            Ok(())
        }
    }

    fn in_use(&self, path: &str) -> bool {
        self.locks.iter().map(|lock| &lock.path).chain(self.files.iter().flatten().map(|open| &open.path))
            .any(|other| fs::within(other, path))
    }

    fn new_lock(&mut self, path: String, exclusive: bool, skip: Option<usize>) -> Result<i32, Error> {
        self.conflict(&path, exclusive, skip)?;
        let raw = t::FileLock {
            fl_Link: t::BPTR(0),
            fl_Key: key(&path),
            fl_Access: if exclusive { t::EXCLUSIVE_LOCK } else { t::SHARED_LOCK },
            fl_Task: self.port,
            fl_Volume: t::BPTR((self.volume as u32 >> 2) as _),
        };
        let lock = Box::new(Lock { raw, path, exclusive, listing: Vec::new() });
        let bptr = (ptr::addr_of!(*lock) as u32 >> 2) as i32;
        self.locks.push(lock);
        Ok(bptr)
    }

    fn free_lock(&mut self, lock: i32) -> Result<i32, Error> {
        if lock != 0 {
            let index = self.lock_index(lock)?;
            self.locks.swap_remove(index);
        }
        Ok(t::DOSTRUE)
    }

    unsafe fn examine_next(&mut self, lock: i32, fib: *mut t::FileInfoBlock) -> Result<i32, Error> {
        let index = if lock == 0 { return Err(Error::INVALID_LOCK) } else { self.lock_index(lock)? };
        // SAFETY: DOS passes the FileInfoBlock of the previous Examine or ExNext.
        let position = unsafe { (*fib).fib_DiskKey }.max(0) as usize;
        if position == 0 {
            let path = self.locks[index].path.clone();
            self.locks[index].listing = self.fs.list(&path)?;
        }
        let entry = self.locks[index].listing.get(position).ok_or(Error::NO_MORE_ENTRIES)?;
        // SAFETY: as above.
        unsafe { fill_fib(fib, entry, position as i32 + 1, false) };
        Ok(t::DOSTRUE)
    }

    fn file(&mut self, id: i32) -> Result<&mut Open<F::File>, Error> {
        let slot = usize::try_from(id).ok().and_then(|id| id.checked_sub(1)).ok_or(Error::INVALID_LOCK)?;
        self.files.get_mut(slot).and_then(Option::as_mut).ok_or(Error::INVALID_LOCK)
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
        let slot = match self.files.iter().position(Option::is_none) {
            Some(slot) => { self.files[slot] = open; slot }
            None => { self.files.push(open); self.files.len() - 1 }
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
        let index = self.lock_index(lock)?;
        let (path, exclusive) = (self.locks[index].path.clone(), self.locks[index].exclusive);
        let mode = if exclusive { OpenMode::Update } else { OpenMode::Read };
        // SAFETY: Arg1 is the FileHandle being opened.
        unsafe { self.attach(handle, path, mode, Some(index)) }?;
        // On success the file handle takes the lock's place.
        self.locks.swap_remove(index);
        Ok(t::DOSTRUE)
    }

    fn close(&mut self, id: i32) -> Result<i32, Error> {
        self.file(id)?;
        let open = self.files[id as usize - 1].take().ok_or(Error::INVALID_LOCK)?;
        self.fs.close(open.file).map(|()| t::DOSTRUE)
    }

    /// Reads or writes `Arg3` bytes at `Arg2` until done or the filesystem
    /// stops, as DOS programs expect of a file.
    unsafe fn transfer(&mut self, a: [i32; 4], write: bool) -> (i32, i32) {
        let length = a[2].max(0) as usize;
        let Self { fs, files, .. } = self;
        let Some(open) = usize::try_from(a[0]).ok().and_then(|id| id.checked_sub(1))
            .and_then(|slot| files.get_mut(slot)).and_then(Option::as_mut) else {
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
        let paths = self.locks.iter_mut().map(|lock| &mut lock.path)
            .chain(self.files.iter_mut().flatten().map(|open| &mut open.path));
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
        let in_use = self.busy();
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
            data.id_VolumeNode = t::BPTR((self.volume as u32 >> 2) as _);
            data.id_InUse = if in_use { t::DOSTRUE } else { 0 };
        }
        t::DOSTRUE
    }
}
