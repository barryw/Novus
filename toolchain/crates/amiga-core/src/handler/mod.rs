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
use amiga_sys::{dos, exec, exec_base, types as t};
#[cfg(target_arch = "m68k")]
use core::ptr;

/// Makes DOS load `dn_Handler` again for the next start of this device: a
/// restart from this image would find its statics as this run left them.
// ponytail: the image stays in memory until reboot, since a running process
// cannot unload its own segments; free it from DOS's exit code if SHUTDOWN
// cycles ever matter.
#[cfg(target_arch = "m68k")]
unsafe fn spend_image(node: *mut t::DeviceNode) {
    // SAFETY: the caller checked that `node` is the live mount entry.
    unsafe { (*node).dn_SegList = t::BPTR(0) };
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
    /// [`FileSystem::start`] or creating the volume failed; DOS was told so.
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
#[cfg(target_arch = "m68k")]
pub fn serve(mut handle: impl FnMut(Request) -> (i32, i32)) -> Result<(), HandlerError> {
    let dos = Dos::startup().ok_or(HandlerError::DosUnavailable)?;
    // SAFETY: this function runs inside a DOS process, so WaitPkt uses its port.
    let startup = unsafe { dos::WaitPkt(dos.raw()) };
    if startup.is_null() { return Err(HandlerError::NoStartupPacket); }
    // SAFETY: the startup packet is live until ReplyPkt. The DOS node and
    // process are checked before either field is dereferenced.
    let node = unsafe {
        let node = baddr::<t::DosList>((*startup).dp_Arg3 as u32);
        let process = exec::FindTask(exec_base(), ptr::null_mut()).cast::<t::Process>();
        if (*startup).dp_Type != t::ACTION_STARTUP as i32 || !is_ram(node) || !is_ram(process) {
            dos::ReplyPkt(dos.raw(), startup, 0, t::ERROR_OBJECT_WRONG_TYPE as i32);
            return Err(HandlerError::InvalidStartup);
        }
        spend_image(node.cast());
        (*node).dol_Task = &raw mut (*process).pr_MsgPort;
        dos::ReplyPkt(dos.raw(), startup, -1, 0);
        node
    };
    loop {
        // SAFETY: WaitPkt returns a packet owned by the current handler port.
        let packet = unsafe { dos::WaitPkt(dos.raw()) };
        if packet.is_null() { continue; }
        let action = unsafe { (*packet).dp_Type };
        if action == t::ACTION_DIE as i32 {
            // SAFETY: under Forbid DOS sees no port for the device from now
            // on, so it starts a new handler for the next request; packets
            // already queued are refused. The process ends inside this
            // Forbid (the startup code keeps it for handlers), so nothing
            // reaches the port after the last is drained.
            unsafe {
                exec::Forbid(exec_base());
                (*node).dol_Task = ptr::null_mut();
                loop {
                    let message = exec::GetMsg(exec_base(), &raw mut (*exec::FindTask(exec_base(), ptr::null_mut()).cast::<t::Process>()).pr_MsgPort);
                    if message.is_null() { break; }
                    let queued = (*message).mn_Node.ln_Name.cast::<t::DosPacket>();
                    let kind = (*queued).dp_Type;
                    let transfer = [t::ACTION_READ as i32, t::ACTION_WRITE as i32, t::ACTION_SEEK as i32];
                    let failed = if transfer.contains(&kind) { -1 } else { 0 };
                    dos::ReplyPkt(dos.raw(), queued, failed, t::ERROR_DEVICE_NOT_MOUNTED as i32);
                }
                dos::ReplyPkt(dos.raw(), packet, -1, 0);
            }
            return Ok(());
        }
        let request = unsafe { Request { action, arguments: [
            (*packet).dp_Arg1, (*packet).dp_Arg2, (*packet).dp_Arg3,
            (*packet).dp_Arg4, (*packet).dp_Arg5, (*packet).dp_Arg6, (*packet).dp_Arg7,
        ] } };
        let (result, error) = handle(request);
        // SAFETY: packet stays live until ReplyPkt returns it to its sender.
        unsafe { dos::ReplyPkt(dos.raw(), packet, result, error) };
    }
}
