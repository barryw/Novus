//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn memory(exec: &Exec) {
    if let Some(block) = exec.AllocMem(64, t::MEMF_PUBLIC | t::MEMF_CLEAR) {
        let _: (*mut u8, usize, bool) = (block.as_ptr(), block.len(), block.is_empty());
        let _: u32 = exec.TypeOfMem(block.as_ptr());
        exec.FreeMem(block);
    }
    let _: u32 = exec.TypeOfMem(core::ptr::null::<t::Task>());
    let kept: Option<NonNull<u8>> = exec.AllocMem(8, 0).map(|block| block.into_raw());
    if let Some(kept) = kept {
        // SAFETY: compile-only.
        drop(unsafe { amiga_sys::exec::Memory::from_raw(exec, kept, 8) });
    }
    let (from, mut to) = ([1u8; 8], [0u8; 4]);
    let _: usize = exec.CopyMem(&from, &mut to);
    let (from, mut to) = ([1u32; 8], [0u32; 4]);
    let _: usize = exec.CopyMemQuick(&from, &mut to);
    // Marked safe in the review table.
    let _: u32 = exec.AvailMem(t::MEMF_CHIP | t::MEMF_LARGEST) + exec.GetCC();
    exec.CacheClearU();
}

fn pools(exec: &Exec) {
    let Some(pool) = exec.CreatePool(t::MEMF_ANY, 4096, 1024) else { return };
    let first = exec.AllocPooled(&pool, 16);
    if let Some(second) = exec.AllocPooled(&pool, 2048) {
        let _: (*mut u8, usize, bool) = (second.as_ptr(), second.len(), second.is_empty());
        exec.FreePooled(second);
    }
    let kept: Option<NonNull<u8>> = exec.AllocPooled(&pool, 8).map(|memory| memory.into_raw());
    if let Some(kept) = kept {
        // SAFETY: compile-only.
        drop(unsafe { amiga_sys::exec::Pooled::from_raw(&pool, kept, 8) });
    }
    drop(first);
    let header: NonNull<core::ffi::c_void> = pool.as_raw();
    exec.DeletePool(pool);
    if let Some(pool) = exec.CreatePool(0, 0, 0) {
        // SAFETY: compile-only.
        drop(unsafe { amiga_sys::exec::Pool::from_raw(exec, pool.into_raw()) });
    }
}

fn signals(exec: &Exec) {
    if let Some(signal) = exec.AllocSignal(-1) {
        let _: (u8, u32) = (signal.number(), signal.mask());
        let _: u32 = exec.Wait(signal.mask() | t::SIGBREAKF_CTRL_C);
        exec.FreeSignal(signal);
    }
    if let Some(number) = exec.AllocSignal(31).map(|signal| signal.into_raw()) {
        // SAFETY: compile-only.
        drop(unsafe { amiga_sys::exec::SignalBit::from_raw(exec, number) });
    }
}

fn arbitration(exec: &Exec) {
    let forbidden = exec.Forbid();
    let nested = exec.Forbid();
    let port: Option<NonNull<t::MsgPort>> = exec.FindPort(c"REXX");
    let semaphore: Option<NonNull<t::SignalSemaphore>> = exec.FindSemaphore(c"name");
    let resource: Option<NonNull<core::ffi::c_void>> = exec.OpenResource(c"ciaa.resource");
    exec.Permit(forbidden);
    drop(nested);
    // SAFETY: compile-only.
    let disabled = unsafe { exec.Disable() };
    exec.Enable(disabled);
    // SAFETY: compile-only.
    let _disabled = unsafe { exec.Disable() };
}

fn ports(exec: &Exec) {
    let Some(port) = exec.CreateMsgPort() else { return };
    let _: u32 = exec.Wait(port.signal_mask());
    let waited: Option<NonNull<t::Message>> = exec.WaitPort(&port);
    while let Some(message) = exec.GetMsg(&port) {
        // SAFETY: compile-only.
        unsafe { exec.ReplyMsg(message) };
    }
    // The raw port still serves the vectors that keep their contract.
    // SAFETY: compile-only.
    let request = unsafe { exec.CreateIORequest(port.as_raw(), 40) };
    let raw: NonNull<t::MsgPort> = port.as_raw();
    exec.DeleteMsgPort(port);
    if let Some(port) = exec.CreateMsgPort() {
        // SAFETY: compile-only.
        let borrowed = core::mem::ManuallyDrop::new(unsafe { amiga_sys::exec::MsgPort::from_raw(exec, port.as_raw()) });
        let _ = exec.GetMsg(&borrowed);
        let _: NonNull<t::MsgPort> = port.into_raw();
    }
}

fn lists(exec: &Exec) {
    if let Some(v45) = exec.v45() {
        // SAFETY: compile-only; the pointers are overwritten.
        let mut list = unsafe { core::mem::zeroed::<t::MinList>() };
        v45.NewMinList(&mut list);
        // A level also has the reviewed methods of older vectors.
        let _ = v45.AllocMem(8, 0);
    }
}

fn main() {
    let _ = (memory as fn(_), pools as fn(_), signals as fn(_), arbitration as fn(_), ports as fn(_), lists as fn(_));
}
