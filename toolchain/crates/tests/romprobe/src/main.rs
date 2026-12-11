//! Loads rom-stub.rommod and runs its ROMTag. Default mode: the resource
//! appears with value 42 and is removed again. `panic` mode: with the public
//! port rom-stub.panic present, the resident's initialization panics, so
//! InitResident must return null, publish no resource, and free what it took.
use amiga_core::Dos;
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::CString;

#[repr(C)]
struct Resource {
    header: t::Node,
    value: u32,
}

/// Name of the port that makes rom-stub's initialization panic.
const PANIC_PORT: &core::ffi::CStr = c"rom-stub.panic";

fn check(path: &str, name: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid resident path")?;
    let name = CString::new(name).map_err(|_| "invalid resource name")?;
    let segment = unsafe { dos::LoadSeg(dos_base.raw(), path.as_ptr().cast()) };
    if segment.is_null() {
        return Err("LoadSeg failed".into());
    }
    let resident = (((segment.0 as usize) << 2) + 8) as *mut t::Resident;
    let result = unsafe { exec::InitResident(exec_base(), resident, segment.0 as u32) };
    if result.is_null() {
        unsafe { dos::UnLoadSeg(dos_base.raw(), segment) };
        return Err("InitResident failed".into());
    }
    let found = unsafe { exec::OpenResource(exec_base(), name.as_ptr().cast()) };
    if found != result {
        // Leave both in place: removing or freeing a pointer the resident did
        // not publish corrupts memory.
        return Err(format!("InitResident returned {result:?}, but the published resource is {found:?}"));
    }
    let value = if found.is_null() {
        None
    } else {
        Some(unsafe { (*(found as *const Resource)).value })
    };
    unsafe {
        exec::RemResource(exec_base(), result);
        exec::FreeMem(exec_base(), result, core::mem::size_of::<Resource>() as u32);
        dos::UnLoadSeg(dos_base.raw(), segment);
    }
    if value != Some(42) {
        return Err(format!("OpenResource value {value:?}"));
    }
    Ok(())
}

/// Runs the resident with its panic port present; it must refuse cleanly.
fn check_panic(path: &str, name: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid resident path")?;
    let name = CString::new(name).map_err(|_| "invalid resource name")?;
    let port = unsafe { exec::CreateMsgPort(exec_base()) };
    if port.is_null() {
        return Err("CreateMsgPort failed".into());
    }
    // SAFETY: a fresh port, named by a static string and public until RemPort.
    unsafe {
        (*port).mp_Node.ln_Name = PANIC_PORT.as_ptr().cast_mut().cast();
        (*port).mp_Node.ln_Pri = 0;
        exec::AddPort(exec_base(), port);
    }
    // Twice: the first load settles DOS's one-time allocations.
    let mut outcome = Ok(());
    for run in 0..2 {
        let stale = unsafe { exec::OpenResource(exec_base(), name.as_ptr().cast()) };
        if !stale.is_null() {
            outcome = Err(format!("resource {stale:?} was published before run {run}"));
            break;
        }
        let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        let segment = unsafe { dos::LoadSeg(dos_base.raw(), path.as_ptr().cast()) };
        if segment.is_null() {
            outcome = Err(format!("LoadSeg failed on run {run}"));
            break;
        }
        let resident = (((segment.0 as usize) << 2) + 8) as *mut t::Resident;
        let result = unsafe { exec::InitResident(exec_base(), resident, segment.0 as u32) };
        let found = unsafe { exec::OpenResource(exec_base(), name.as_ptr().cast()) };
        let nesting = unsafe { ((*exec_base()).TDNestCnt, (*exec_base()).IDNestCnt) };
        if !result.is_null() || !found.is_null() {
            // Leave a published resource and its code in place: freeing
            // them under a resource another task may have found is worse.
            outcome = Err(format!("panicking resident was accepted: InitResident {result:?}, OpenResource {found:?}"));
            break;
        }
        unsafe { dos::UnLoadSeg(dos_base.raw(), segment) };
        let after = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
        if nesting != (-1, -1) {
            outcome = Err(format!("Forbid and Disable nesting after the panic: {nesting:?}, expected (-1, -1)"));
            break;
        }
        if run == 1 && before != after {
            outcome = Err(format!("free memory moved from {before} to {after} over a refused resident"));
        }
    }
    unsafe {
        exec::RemPort(exec_base(), port);
        exec::DeleteMsgPort(exec_base(), port);
    }
    outcome
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    match args.as_slice() {
        [_, path, name] => match check(path, name) {
            Ok(()) => println!("PASS ROM resource resident"),
            Err(error) => println!("FAIL ROM resource: {error}"),
        },
        [_, path, name, mode] if mode == "panic" => match check_panic(path, name) {
            Ok(()) => println!("PASS ROM resident panic refused"),
            Err(error) => println!("FAIL ROM resident panic: {error}"),
        },
        _ => println!("FAIL romprobe arguments: <resident-file> <resource-name> [panic]"),
    }
}
