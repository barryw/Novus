use amiga_core::Dos;
use amiga_sys::{dos, exec, exec_base, types as t};
use std::ffi::CString;

#[repr(C)]
struct Resource {
    header: t::Node,
    value: u32,
}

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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, path, name] = args.as_slice() else {
        println!("FAIL romprobe arguments");
        return;
    };
    match check(path, name) {
        Ok(()) => println!("PASS ROM resource resident"),
        Err(error) => println!("FAIL ROM resource: {error}"),
    }
}
