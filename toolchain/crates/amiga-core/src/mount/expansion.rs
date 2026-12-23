use crate::{Dos, FileError, Library, baddr, is_ram};
use amiga_sys::{self as sys, exec, expansion, types as t};
use core::ffi::CStr;
use core::fmt;
use core::ptr::null_mut;

#[derive(Clone, Copy)]
/// A filesystem's load image, loaded for the one unit it is given with.
pub struct HandlerImage<'a> {
    /// Complete Amiga hunk executable for the filesystem handler.
    pub bytes: &'a [u8],
    /// DOS device-node global vector value.
    pub global_vec: u32,
    /// Requested handler stack size in bytes; mount uses at least 4096.
    pub stack: u32,
    /// Handler task priority; zero selects the default priority 10.
    pub priority: i32,
}

/// Device, geometry, and handler information for a temporary DOS mount.
///
/// `name` is a device name without `:`. `env` is the 17-longword DosEnvec
/// returned by `rdb::Model::dos_envec`.
pub struct MountSpec<'a> {
    /// New DOS device name, such as `DH2`, without a trailing colon.
    pub name: &'a CStr,
    /// Exec device driver name, such as `scsi.device`.
    pub driver: &'a CStr,
    /// Unit number passed to the device driver.
    pub unit: u32,
    /// DosEnvec table including table size and DosType.
    pub env: [u32; 17],
    /// The handler image to load for this unit. A Novus handler's image runs
    /// one unit, so given one, the mount loads it rather than share the code
    /// of a live device or `FileSystem.resource` entry of the same DosType,
    /// which it would only share when this is `None`.
    pub image: Option<HandlerImage<'a>>,
}

/// Failure to construct, add, or start a temporary DOS device node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountError {
    /// Device name, driver, or DosEnvec is invalid.
    InvalidName,
    /// No matching live, resource, or supplied handler was found.
    HandlerUnavailable,
    /// Supplied hunk handler could not be staged or loaded.
    HandlerImage,
    /// DOS device name already exists.
    NameInUse,
    /// `expansion.library` could not be opened.
    Expansion,
    /// `MakeDosNode` could not allocate a node.
    MakeNode,
    /// `AddBootNode` rejected the node.
    AddNode,
    /// Handler did not start within the polling interval.
    Start,
    /// DOS refused to remove the temporary node.
    RemoveNode,
}

impl fmt::Display for MountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => "invalid DOS device name",
            Self::HandlerUnavailable => "filesystem handler unavailable",
            Self::HandlerImage => "embedded filesystem image could not be loaded",
            Self::NameInUse => "DOS device name already in use",
            Self::Expansion => "expansion.library unavailable",
            Self::MakeNode => "MakeDosNode failed",
            Self::AddNode => "AddBootNode failed",
            Self::Start => "filesystem handler did not start",
            Self::RemoveNode => "temporary DOS mount could not be removed",
        })
    }
}

/// Unlinks a temporary DOS device name after formatting.
///
/// The device-list write lock permits outstanding `GetDeviceProc` handles.
/// Unlinking establishes neither exclusive ownership nor a point at which
/// callers can free the node or its startup data.
pub fn remove_dos_node(dos: &Dos, name: &CStr) -> Result<(), MountError> {
    let base = dos.raw();
    // SAFETY: RemDosEntry requires the DOS devices list write lock.
    unsafe {
        let flags = t::LDF_DEVICES | t::LDF_WRITE;
        let list = sys::LockDosList(base, flags);
        if list.is_null() { return Err(MountError::RemoveNode); }
        let entry = sys::FindDosEntry(base, list, name.as_ptr().cast(), t::LDF_DEVICES);
        let removed = !entry.is_null() && sys::RemDosEntry(base, entry) != 0;
        sys::UnLockDosList(base, flags);
        if removed { Ok(()) } else { Err(MountError::RemoveNode) }
    }
}

/// A handler to bind. `owned` when its segments were loaded for this mount,
/// so they are unloaded if the mount fails; a live or resource handler's
/// are the system's.
struct Handler { kind: u32, seg: t::BPTR, global_vec: t::BPTR, stack: u32, priority: i32, owned: bool }

fn live_handler(dos: &Dos, family: u32) -> Option<Handler> {
    let mut list = dos.lock_devices()?;
    while let Some(entry) = list.next() {
        if entry.dol_Type != t::DLT_DEVICE as i32 { continue; }
        // SAFETY: DOS list lock pins the entry; every BCPL pointer is checked before dereference.
        unsafe {
            let startup = entry.dol_misc.dol_handler.dol_Startup;
            if startup == 0 { continue; }
            let msg = baddr::<t::FileSysStartupMsg>(startup);
            if !is_ram(msg) || (*msg).fssm_Environ.is_null() { continue; }
            let env = baddr::<t::DosEnvec>((*msg).fssm_Environ.0 as u32);
            if !is_ram(env) || (*env).de_TableSize < 16 || (*env).de_DosType & 0xffff_ff00 != family { continue; }
            let node = entry as *const t::DosList as *const t::DeviceNode;
            if (*node).dn_SegList.is_null() { continue; }
            return Some(Handler { kind: (*node).dn_Type, seg: (*node).dn_SegList,
                global_vec: (*node).dn_GlobalVec, stack: (*node).dn_StackSize,
                priority: (*node).dn_Priority, owned: false });
        }
    }
    None
}

fn resource_handler(family: u32) -> Option<Handler> {
    let base = sys::exec_base();
    // SAFETY: FileSystem.resource is OS-owned; Forbid pins its list during traversal.
    unsafe {
        let resource = exec::OpenResource(base, c"FileSystem.resource".as_ptr().cast()) as *const t::FileSysResource;
        if resource.is_null() { return None; }
        exec::Forbid(base);
        let mut entry = (*resource).fsr_FileSysEntries.lh_Head as *const t::FileSysEntry;
        let mut found = None;
        while !entry.is_null() && !(*entry).fse_Node.ln_Succ.is_null() {
            if (*entry).fse_DosType & 0xffff_ff00 == family && !(*entry).fse_SegList.is_null() {
                found = Some(Handler { kind: (*entry).fse_Type, seg: (*entry).fse_SegList,
                    global_vec: (*entry).fse_GlobalVec, stack: (*entry).fse_StackSize,
                    priority: (*entry).fse_Priority, owned: false });
                break;
            }
            entry = (*entry).fse_Node.ln_Succ as *const t::FileSysEntry;
        }
        exec::Permit(base);
        found
    }
}

fn image_handler(dos: &Dos, image: &HandlerImage<'_>) -> Result<Handler, MountError> {
    if image.bytes.is_empty() { return Err(MountError::HandlerImage); }
    for index in 0..1000 {
        let mut path = *b"RAM:hdpart-fs-000\0";
        path[14] = b'0' + (index / 100) as u8;
        path[15] = b'0' + ((index / 10) % 10) as u8;
        path[16] = b'0' + (index % 10) as u8;
        let name = CStr::from_bytes_with_nul(&path).unwrap();
        match dos.write_new_file(name, image.bytes) {
            Err(FileError::Exists) => continue,
            Err(_) => {
                // A short write leaves part of the image in RAM:.
                let _ = dos.delete_file(name);
                return Err(MountError::HandlerImage);
            }
            Ok(()) => {}
        }
        // SAFETY: name is NUL-terminated and LoadSeg copies image to owned memory.
        let seg = unsafe { sys::LoadSeg(dos.raw(), name.as_ptr().cast()) };
        let _ = dos.delete_file(name);
        if seg.is_null() { return Err(MountError::HandlerImage); }
        return Ok(Handler { kind: t::DLT_DEVICE, seg, global_vec: t::BPTR(image.global_vec as i32),
            stack: image.stack, priority: image.priority, owned: true });
    }
    Err(MountError::HandlerImage)
}

/// Constructs a DOS node and binds the spec's handler image, or with none, the
/// code of a live device or `FileSystem.resource` entry of the same DosType.
/// The handler is found before the node is made, so a mount with no handler
/// leaves nothing behind. Once added, the node remains in DOS until reboot,
/// even if its handler cannot start: expansion has no call that frees it.
pub fn mount_default_filesystem(dos: &Dos, spec: &MountSpec<'_>) -> Result<(), MountError> {
    let name = spec.name.to_bytes();
    if name.is_empty() || name.len() > 31 || !name.iter().all(|b| b.is_ascii_graphic() && *b != b':' && *b != b'/')
        || spec.driver.to_bytes().is_empty() || spec.env[0] != 16 {
        return Err(MountError::InvalidName);
    }
    let base = dos.raw();
    // SAFETY: FindDosEntry runs while DOS device list holds read lock.
    unsafe {
        let flags = t::LDF_DEVICES | t::LDF_READ;
        let list = sys::LockDosList(base, flags);
        if list.is_null() { return Err(MountError::NameInUse); }
        let occupied = !sys::FindDosEntry(base, list, spec.name.as_ptr().cast(), t::LDF_DEVICES).is_null();
        sys::UnLockDosList(base, flags);
        if occupied { return Err(MountError::NameInUse); }
    }
    let library = Library::open(c"expansion.library", 37).ok_or(MountError::Expansion)?;
    let expansion = library.raw() as expansion::Base;
    let family = spec.env[16] & 0xffff_ff00;
    let default_ffs = family == 0x444f_5300 && spec.env[16] & 0xff <= 7;
    let handler = if default_ffs {
        None
    } else if let Some(image) = spec.image.as_ref() {
        Some(image_handler(dos, image)?)
    } else {
        Some(live_handler(dos, family).or_else(|| resource_handler(family)).ok_or(MountError::HandlerUnavailable)?)
    };
    // Segments this mount loaded are unloaded if no node takes them.
    let unload = |handler: &Option<Handler>| {
        if let Some(handler) = handler.as_ref().filter(|handler| handler.owned) {
            // SAFETY: LoadSeg made these segments and nothing else has them.
            unsafe { sys::UnLoadSeg(dos.raw(), handler.seg) };
        }
    };
    let mut packet = [0u32; 21];
    packet[0] = spec.name.as_ptr() as u32;
    packet[1] = spec.driver.as_ptr() as u32;
    packet[2] = spec.unit;
    packet[4..].copy_from_slice(&spec.env);
    // SAFETY: MakeDosNode copies names and environment from this packet.
    let node = unsafe { sys::MakeDosNode(expansion, packet.as_ptr().cast()) };
    if node.is_null() {
        unload(&handler);
        return Err(MountError::MakeNode);
    }
    if let Some(handler) = handler.as_ref() {
        // SAFETY: MakeDosNode returned writable DeviceNode; handler fields come from OS or LoadSeg.
        unsafe {
            (*node).dn_Type = handler.kind;
            (*node).dn_SegList = handler.seg;
            (*node).dn_GlobalVec = if handler.global_vec.is_null() { t::BPTR(-1) } else { handler.global_vec };
            (*node).dn_StackSize = handler.stack.max(4096);
            (*node).dn_Priority = if handler.priority == 0 { 10 } else { handler.priority };
        }
    }
    // AddBootNode binds the default ROM FFS handler when no handler fields were supplied.
    // SAFETY: node was made by MakeDosNode; null configDev keeps it nonbootable.
    if unsafe { sys::AddBootNode(expansion, -128, 0, node, null_mut()) } == 0 {
        // shortcut: MakeDosNode has no public release API; failed node lives until reboot.
        unload(&handler);
        return Err(MountError::AddNode);
    }
    let mut path = [0u8; 34];
    path[..name.len()].copy_from_slice(name);
    path[name.len()] = b':';
    let path = CStr::from_bytes_with_nul(&path[..name.len() + 2]).map_err(|_| MountError::InvalidName)?;
    // Handler start is asynchronous; avoid sending Format during disk initialization.
    unsafe { sys::Delay(base, 25) };
    for _ in 0..40 {
        // SAFETY: GetDeviceProc is paired with FreeDeviceProc; path is NUL-terminated.
        let proc = unsafe { sys::GetDeviceProc(base, path.as_ptr().cast(), null_mut()) };
        if !proc.is_null() {
            unsafe { sys::FreeDeviceProc(base, proc); sys::Delay(base, 5) };
            return Ok(());
        }
        unsafe { sys::Delay(base, 5) };
    }
    Err(MountError::Start)
}
