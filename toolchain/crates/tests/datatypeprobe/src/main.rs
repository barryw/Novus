use amiga_core::{Dos, Library};
use amiga_sys::{datatypes, dos, types as t};
use std::ffi::{CStr, CString};

fn check(path: &str, expected: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let datatype =
        Library::open(c"datatypes.library", 39).ok_or("datatypes.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid sample path")?;
    let lock = unsafe { dos::Lock(dos_base.raw(), path.as_ptr().cast(), t::SHARED_LOCK) };
    if lock.is_null() {
        return Err("cannot lock sample".into());
    }
    let tags = [t::TagItem {
        ti_Tag: t::TAG_DONE,
        ti_Data: 0,
    }];
    let found = unsafe {
        datatypes::ObtainDataTypeA(
            datatype.raw().cast(),
            t::DTST_FILE,
            lock.0 as usize as t::APTR,
            tags.as_ptr(),
        )
    };
    unsafe { dos::UnLock(dos_base.raw(), lock) };
    if found.is_null() {
        return Err("ObtainDataTypeA did not recognize sample".into());
    }
    let name = unsafe { CStr::from_ptr((*(*found).dtn_Header).dth_Name.cast()) }
        .to_string_lossy()
        .into_owned();
    unsafe { datatypes::ReleaseDataType(datatype.raw().cast(), found) };
    if name != expected {
        return Err(format!("recognized {name}, expected {expected}"));
    }
    let object = unsafe {
        datatypes::NewDTObjectA(datatype.raw().cast(), path.as_ptr().cast(), tags.as_ptr())
    };
    if object.is_null() {
        return Err("NewDTObjectA rejected sample".into());
    }
    unsafe { datatypes::DisposeDTObject(datatype.raw().cast(), object) };
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, path, expected] = args.as_slice() else {
        println!("FAIL datatypeprobe arguments");
        return;
    };
    match check(path, expected) {
        Ok(()) => println!("PASS datatype descriptor and object"),
        Err(error) => println!("FAIL datatype descriptor: {error}"),
    }
}
