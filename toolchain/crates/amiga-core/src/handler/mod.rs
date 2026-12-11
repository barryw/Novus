//! DOS handler startup and packet dispatch.
#![cfg_attr(target_arch = "m68k", doc = include_str!("guide.md"))]

mod fs;
pub use fs::*;
#[cfg(target_arch = "m68k")]
mod packets;
#[cfg(target_arch = "m68k")]
pub use packets::run;

#[cfg(target_arch = "m68k")]
use crate::{Dos, baddr, is_ram};
#[cfg(target_arch = "m68k")]
use amiga_sys::exit::Tracked;
#[cfg(target_arch = "m68k")]
use amiga_sys::{dos, exec, exec_base, types as t};
#[cfg(target_arch = "m68k")]
use core::ptr;

#[cfg(target_arch = "m68k")]
unsafe extern "C" {
    /// The error crt0 refuses `ACTION_STARTUP` with if the program ends
    /// before taking it; zero once taken.
    static mut __amiga_startup_refusal: i32;
}

/// Waits for the `ACTION_STARTUP` packet DOS sends a handler. Once it is
/// here the caller answers it, so crt0 no longer does at the program's end.
#[cfg(target_arch = "m68k")]
unsafe fn take_startup(dos: dos::Base) -> *mut t::DosPacket {
    // SAFETY: the caller is a DOS process, so WaitPkt reads its port. The
    // startup code wrote the refusal before main, and this process alone
    // reads it.
    unsafe {
        let packet = dos::WaitPkt(dos);
        if !packet.is_null() {
            (&raw mut __amiga_startup_refusal).write_volatile(0);
        }
        packet
    }
}

/// Makes DOS load `dn_Handler` again for the next start of this device: a
/// restart from this image would find its statics as this run left them.
/// When the image is this process's alone, DOS is also told to unload it
/// once the process has ended, since a process cannot unload the code it
/// runs: the image DOS started the process from, held by no other device,
/// `FileSystem.resource` entry, or resident segment. A shared image stays
/// loaded, as it did before, since unloading it would leave its other
/// holders pointing at freed memory.
///
/// A node that names no handler to load (`dn_Handler` zero, as an RDB
/// partition's or a [`crate::mount::mount_default_filesystem`] unit's has)
/// keeps the image, which then stays loaded: with no code at all, the node
/// would be one that `AddBootNode`'s Autodoc gives "the standard dos file
/// handler", which could take this filesystem's partition for its own. The
/// next start of the unit runs the image again, and the startup code
/// refuses it.
#[cfg(target_arch = "m68k")]
unsafe fn take_image(node: *mut t::DeviceNode, process: *mut t::Process) {
    let exec = exec_base();
    // SAFETY: the caller checked that `node` and `process` are live. Forbid
    // keeps the lists read below from changing and is how the resident list
    // must be read.
    unsafe {
        if (*node).dn_Handler.is_null() {
            return;
        }
        exec::Forbid(exec);
        let image = (*node).dn_SegList;
        (*node).dn_SegList = t::BPTR(0);
        if !image.is_null() && started_from(process) == image && !held_elsewhere(image) {
            (*process).pr_Flags |= t::PRF_FREESEGLIST as i32;
        }
        exec::Permit(exec);
    }
}

/// The image DOS started `process` from: entry 3 of its segment array, which
/// is the one DOS unloads at exit when `PRF_FREESEGLIST` is set. Entry 0 is
/// not the array's length: it counts the BCPL library segments before the
/// program's (2 in dos.library 47), so it says nothing about entry 3.
#[cfg(target_arch = "m68k")]
unsafe fn started_from(process: *mut t::Process) -> t::BPTR {
    let array = baddr::<t::BPTR>(unsafe { (*process).pr_SegList }.0 as u32);
    // SAFETY: every process DOS starts has entry 3 (dos.library 47 allocates
    // five entries), and DOS's exit reads it without looking at entry 0.
    unsafe { if is_ram(array) { *array.add(3) } else { t::BPTR(0) } }
}

/// True when a `FileSystem.resource` entry, a device in the DOS list, or a
/// resident segment holds `image`. Called under Forbid.
#[cfg(target_arch = "m68k")]
unsafe fn held_elsewhere(image: t::BPTR) -> bool {
    let exec = exec_base();
    // SAFETY: Forbid, held by the caller, keeps every list walked here from
    // changing. Only the DOS list's semaphore is skipped: a task that holds
    // it cannot run, and each change it makes is one link, so the list read
    // is whole.
    unsafe {
        let resource = exec::OpenResource(exec, c"FileSystem.resource".as_ptr().cast()).cast::<t::FileSysResource>();
        if !resource.is_null() {
            let mut entry = (*resource).fsr_FileSysEntries.lh_Head.cast::<t::FileSysEntry>();
            while !(*entry).fse_Node.ln_Succ.is_null() {
                if (*entry).fse_SegList == image {
                    return true;
                }
                entry = (*entry).fse_Node.ln_Succ.cast();
            }
        }
        let Some(dos) = Dos::startup() else { return true };
        let info = baddr::<t::DosInfo>((*(*dos.raw().cast::<t::DosLibrary>()).dl_Root).rn_Info.0 as u32);
        let mut entry = baddr::<t::DosList>((*info).di_DevInfo.0 as u32);
        while !entry.is_null() {
            if (*entry).dol_Type == t::DLT_DEVICE as i32 && (*entry).dol_misc.dol_handler.dol_SegList == image {
                return true;
            }
            entry = baddr((*entry).dol_Next.0 as u32);
        }
        let mut segment = baddr::<t::Segment>((*info).di_McName.0 as u32);
        while !segment.is_null() {
            if (*segment).seg_Seg == image {
                return true;
            }
            segment = baddr((*segment).seg_Next.0 as u32);
        }
        false
    }
}

/// Failure before a handler can enter its packet loop.
#[cfg(target_arch = "m68k")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerError {
    /// AmigaDOS process startup did not supply an open DOS library.
    DosUnavailable,
    /// DOS did not deliver a startup packet.
    NoStartupPacket,
    /// Startup packet did not identify a live DOS node or process port.
    InvalidStartup,
    /// [`FileSystem::start`] or creating the volume failed, or there was no
    /// memory to list the handler for the program's end; DOS was told so.
    Start(Error),
}

/// Copy of a DOS packet's action and seven 32-bit arguments.
///
/// Arguments may encode BCPL or machine pointers. Interpreting one requires
/// the action-specific NDK contract and unsafe pointer validation.
#[cfg(target_arch = "m68k")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// `ACTION_*` packet type.
    pub action: i32,
    /// Raw `dp_Arg1` through `dp_Arg7` values.
    pub arguments: [i32; 7],
}

/// Runs a DOS handler until `ACTION_DIE` is received.
///
/// The first packet is treated as startup, acknowledged only after the DOS
/// node points to this process's message port. Callback returns `(Res1, Res2)`
/// for ordinary packets; unhandled actions should return
/// `(0, ERROR_ACTION_NOT_KNOWN)`. `ACTION_DIE` is handled by this function.
///
/// If the program ends while serving, by a panic in the callback or
/// otherwise, the packet being answered fails and the device node stops
/// pointing at this process. The process then refuses every packet but
/// `ACTION_FREE_LOCK` and `ACTION_END`, which succeed, and never ends: what
/// the callback gave out is not known here, and a client that frees a lock
/// later must find a port that answers.
#[cfg(target_arch = "m68k")]
pub fn serve(mut handle: impl FnMut(Request) -> (i32, i32)) -> Result<(), HandlerError> {
    let dos = Dos::startup().ok_or(HandlerError::DosUnavailable)?;
    let base = dos.raw();
    // SAFETY: this function runs inside a DOS process.
    let startup = unsafe { take_startup(base) };
    if startup.is_null() { return Err(HandlerError::NoStartupPacket); }
    // SAFETY: the startup packet is live until ReplyPkt. The DOS node and
    // process are checked before either field is dereferenced. Every later
    // packet is in flight in the listed state until it is replied once.
    unsafe {
        let node = baddr::<t::DosList>((*startup).dp_Arg3 as u32);
        let process = exec::FindTask(exec_base(), ptr::null_mut()).cast::<t::Process>();
        if (*startup).dp_Type != t::ACTION_STARTUP as i32 || !is_ram(node) || !is_ram(process) {
            dos::ReplyPkt(base, startup, 0, t::ERROR_OBJECT_WRONG_TYPE as i32);
            return Err(HandlerError::InvalidStartup);
        }
        let port = &raw mut (*process).pr_MsgPort;
        let Ok(mut held) = Tracked::new(packets::Served::<()>::new(base, port, node, true)) else {
            dos::ReplyPkt(base, startup, 0, Error::NO_FREE_STORE.0);
            return Err(HandlerError::Start(Error::NO_FREE_STORE));
        };
        take_image(node.cast(), process);
        (*node).dol_Task = port;
        dos::ReplyPkt(base, startup, -1, 0);
        loop {
            let packet = dos::WaitPkt(base);
            if packet.is_null() { continue; }
            let action = (*packet).dp_Type;
            held.packet = packet;
            if action == t::ACTION_DIE as i32 {
                held.close(true);
                return Ok(());
            }
            let request = Request { action, arguments: [
                (*packet).dp_Arg1, (*packet).dp_Arg2, (*packet).dp_Arg3,
                (*packet).dp_Arg4, (*packet).dp_Arg5, (*packet).dp_Arg6, (*packet).dp_Arg7,
            ] };
            let (result, error) = handle(request);
            held.reply(result, error);
        }
    }
}
