#![feature(asm_experimental_arch)]
use amiga_core::commodities::{Broker, BrokerError, Event};
use amiga_core::{Dos, Library};
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::{CStr, CString};

fn generated(path: &str, name: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid program path")?;
    let name = CString::new(name).map_err(|_| "invalid broker name")?;
    let segment = unsafe { dos::LoadSeg(dos_base.raw(), path.as_ptr().cast()) };
    if segment.is_null() { return Err("cannot load generated commodity".into()); }
    let tags = [
        t::TagItem { ti_Tag: t::NP_Seglist, ti_Data: segment.0 as u32 },
        t::TagItem { ti_Tag: t::NP_FreeSeglist, ti_Data: 1 },
        t::TagItem { ti_Tag: t::NP_Cli, ti_Data: 1 },
        t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: 8192 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    let child = unsafe { dos::CreateNewProc(dos_base.raw(), tags.as_ptr()) };
    if child.is_null() {
        unsafe { dos::UnLoadSeg(dos_base.raw(), segment) };
        return Err("cannot start generated commodity".into());
    }
    let broker_name: &CStr = &name;
    let mut registered = false;
    for _ in 0..100 {
        match Broker::open(broker_name, c"probe", c"probe") {
            Err(BrokerError::Registration(code)) if code == t::CBERR_DUP as i32 => { registered = true; break; }
            Ok(broker) => drop(broker),
            Err(error) => return Err(format!("broker check: {error}")),
        }
        unsafe { dos::Delay(dos_base.raw(), 5) };
    }
    if !registered { return Err("generated commodity never registered".into()); }
    unsafe { exec::Signal(exec_base(), (&raw mut (*child).pr_Task).cast(), t::SIGBREAKF_CTRL_C) };
    for _ in 0..100 {
        if let Ok(broker) = Broker::open(broker_name, c"probe", c"probe") {
            drop(broker);
            return Ok(());
        }
        unsafe { dos::Delay(dos_base.raw(), 5) };
    }
    Err("generated commodity did not clean up after Ctrl-C".into())
}

/// Exchange's private `BrokerCommand` vector (commodities.library -198):
/// posts one `CXM_COMMAND` message to the named broker's port.
fn broker_command(base: *mut t::Library, name: &CStr, id: u32) -> i32 {
    let result: u32;
    // SAFETY: base is open commodities.library; name is NUL-terminated.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-198, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base as u32,
            inlateout("d0") id => result,
            lateout("d1") _,
            inlateout("a0") name.as_ptr() as u32 => _,
            lateout("a1") _,
        );
    }
    result as i32
}

/// Two commands queued before the first `next_event` must both be delivered.
/// A delayed Ctrl-C turns a lost second command into a failure, not a hang.
fn queued() -> Result<(), String> {
    let name = c"RustQueueProbe";
    let broker = Broker::open(name, c"probe", c"probe").map_err(|error| format!("open: {error}"))?;
    let library = Library::open(c"commodities.library", 37).ok_or("commodities.library unavailable")?;
    for id in [t::CXCMD_APPEAR, t::CXCMD_DISAPPEAR] {
        let code = broker_command(library.raw(), name, id);
        if code != 0 { return Err(format!("BrokerCommand returned {code}")); }
    }
    let task = unsafe { exec::FindTask(exec_base(), core::ptr::null()) } as usize;
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?.raw() as usize;
    std::thread::spawn(move || unsafe {
        dos::Delay(dos_base as dos::Base, 150);
        exec::Signal(exec_base(), task as *mut t::Task, t::SIGBREAKF_CTRL_C);
    });
    let mut events = Vec::new();
    while events.len() < 3 && events.last() != Some(&Event::CtrlC) {
        events.push(broker.next_event());
    }
    let expected = [Event::Command(t::CXCMD_APPEAR as i32), Event::Command(t::CXCMD_DISAPPEAR as i32), Event::CtrlC];
    if events != expected {
        return Err(format!("got {events:?}"));
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if let [_, path, name] = args.as_slice() {
        match generated(path, name) {
            Ok(()) => println!("PASS generated commodity registration and Ctrl-C cleanup"),
            Err(error) => println!("FAIL generated commodity: {error}"),
        }
        return;
    }
    match Broker::open(c"RustProbe", c"Rust broker probe", c"Broker lifecycle test") {
        Ok(broker) => {
            drop(broker);
            println!("PASS commodity registration and cleanup");
        }
        Err(error) => println!("FAIL commodity: {error}"),
    }
    match queued() {
        Ok(()) => println!("PASS commodity queued commands"),
        Err(error) => println!("FAIL commodity queued commands: {error}"),
    }
}
