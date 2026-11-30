use amiga_commodities::{Broker, BrokerError};
use amiga_core::Dos;
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::{CStr, CString};

fn generated(path: &str, name: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid program path")?;
    let name = CString::new(name).map_err(|_| "invalid broker name")?;
    let segment = unsafe { dos::LoadSeg(dos_base.raw(), path.as_ptr().cast()) };
    if segment == 0 { return Err("cannot load generated commodity".into()); }
    let tags = [
        t::TagItem { ti_Tag: t::NP_Seglist, ti_Data: segment as u32 },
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
}
