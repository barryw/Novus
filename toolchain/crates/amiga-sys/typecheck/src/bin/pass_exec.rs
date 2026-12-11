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
    // SAFETY: compile-only; the raw FreeMem below frees the block.
    let kept: Option<NonNull<u8>> = exec.AllocMem(8, 0).map(|block| unsafe { block.into_raw() });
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
    // SAFETY: compile-only; the guard made below frees the signal.
    if let Some(number) = exec.AllocSignal(31).map(|signal| unsafe { signal.into_raw() }) {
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
    unsafe { exec.AddPort(port.as_raw()) };
    let raw: NonNull<t::MsgPort> = port.as_raw();
    exec.DeleteMsgPort(port);
    if let Some(port) = exec.CreateMsgPort() {
        // SAFETY: compile-only.
        let borrowed = unsafe { amiga_sys::exec::MsgPort::borrowed(exec, port.as_raw()) };
        let _ = exec.GetMsg(&borrowed);
        // SAFETY: compile-only.
        let raw: NonNull<t::MsgPort> = unsafe { port.into_raw() };
        // SAFETY: compile-only.
        let _: Option<amiga_sys::exec::MsgPort<'_>> = unsafe { amiga_sys::exec::MsgPort::from_raw(exec, raw) };
    }
}

fn requests(exec: &Exec) {
    use amiga_sys::exec::{DeviceRequest, IORequest};
    use amiga_sys::timer::{Command, Unit};
    let Some(port) = exec.CreateMsgPort() else { return };
    // Any NDK request structure; the port moves in and comes back.
    let Some(plain) = exec.CreateIORequest::<t::IORequest>(port) else { return };
    let _: (NonNull<t::IORequest>, u32) = (plain.as_raw(), plain.signal_mask());
    let port: amiga_sys::exec::MsgPort<'_> = exec.DeleteIORequest(plain);
    let Some(standard) = exec.CreateIORequest::<t::IOStdReq>(port) else { return };
    // SAFETY: compile-only.
    let raw: NonNull<t::IOStdReq> = unsafe { standard.into_raw() };
    // SAFETY: compile-only.
    let Some(standard) = (unsafe { IORequest::from_raw(exec, raw) }) else { return };
    let port = exec.DeleteIORequest(standard);
    // The request's type follows from the unit it is opened on.
    let Some(request) = exec.CreateIORequest(port) else { return };
    let opened: Result<DeviceRequest<'_, Unit>, i8> = exec.OpenDevice(Unit::VBlank, request);
    let Ok(mut request) = opened else { return };
    let time = t::timeval { tv_secs: 1, tv_micro: 0 };
    let _: Option<i8> = exec.DoIO(&mut request, Command::GetSysTime);
    let _: Option<t::timeval> = request.read().map(|read: t::timerequest| read.tr_time);
    let _: bool = exec.SendIO(&mut request, Command::AddRequest(time));
    let _: (Unit, u32, bool, NonNull<t::timerequest>) = (request.unit(), request.signal_mask(), request.in_progress(), request.as_raw());
    let _: u32 = exec.Wait(request.signal_mask() | t::SIGBREAKF_CTRL_C);
    let _: bool = exec.CheckIO(&request);
    exec.AbortIO(&request);
    let _: Option<i8> = exec.WaitIO(&mut request);
    // Closed, the request opens another unit.
    let closed: IORequest<'_, t::timerequest> = exec.CloseDevice(request);
    let Ok(mut request) = exec.OpenDevice(Unit::EClock, closed) else { return };
    let _: bool = exec.SendIO(&mut request, Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: 1 }));
    // SAFETY: compile-only.
    let raw: NonNull<t::timerequest> = unsafe { request.into_raw() };
    // SAFETY: compile-only.
    let Some(request) = (unsafe { IORequest::from_raw(exec, raw) }) else { return };
    // SAFETY: compile-only.
    drop(unsafe { DeviceRequest::from_raw(request, Unit::EClock) });
}

/// One struct owns a window's timer beside other things, with `&mut self` methods.
struct Ticker<'a> {
    exec: &'a Exec,
    request: amiga_sys::exec::DeviceRequest<'a, amiga_sys::timer::Unit>,
    ticks: u32,
}

impl<'a> Ticker<'a> {
    fn open(exec: &'a Exec) -> Option<Self> {
        let request = exec.CreateIORequest(exec.CreateMsgPort()?)?;
        Some(Self { exec, request: exec.OpenDevice(amiga_sys::timer::Unit::VBlank, request).ok()?, ticks: 0 })
    }

    fn start(&mut self, micros: u32) {
        self.stop();
        let time = t::timeval { tv_secs: micros / 1_000_000, tv_micro: micros % 1_000_000 };
        self.exec.SendIO(&mut self.request, amiga_sys::timer::Command::AddRequest(time));
    }

    fn stop(&mut self) {
        self.exec.AbortIO(&self.request);
        self.exec.WaitIO(&mut self.request);
    }

    fn wait(&mut self, others: u32) -> u32 {
        let signals = self.exec.Wait(self.request.signal_mask() | others);
        if self.exec.CheckIO(&self.request) && self.exec.WaitIO(&mut self.request) == Some(0) {
            self.ticks += 1;
        }
        signals
    }

    fn now(&self) -> t::timeval {
        let mut now = t::timeval { tv_secs: 0, tv_micro: 0 };
        self.request.device().GetSysTime(&mut now);
        now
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
    let _ = (memory as fn(_), pools as fn(_), signals as fn(_), arbitration as fn(_), ports as fn(_), requests as fn(_), lists as fn(_));
    let _ = (Ticker::open as fn(_) -> _, Ticker::start as fn(&mut _, _), Ticker::wait as fn(&mut _, _) -> _, Ticker::now as fn(&_) -> _);
}
