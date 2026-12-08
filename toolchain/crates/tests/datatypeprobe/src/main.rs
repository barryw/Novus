//! Checks a datatype made from datatype-stub: the descriptor recognizes the
//! sample, the class decodes it to a 2x2 picture (red, green, blue, white),
//! and a truncated file is refused.

use amiga_core::{Dos, Library};
use amiga_sys::{alib, datatypes, dos, types as t};
use std::ffi::{CStr, CString};

const DONE: [t::TagItem; 1] = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];

fn check(path: &str, expected: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let datatype = Library::open(c"datatypes.library", 39).ok_or("datatypes.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid sample path")?;
    let lock = unsafe { dos::Lock(dos_base.raw(), path.as_ptr().cast(), t::SHARED_LOCK) };
    if lock.is_null() {
        return Err("cannot lock sample".into());
    }
    let found = unsafe {
        datatypes::ObtainDataTypeA(datatype.raw().cast(), t::DTST_FILE, lock.0 as usize as t::APTR, DONE.as_ptr())
    };
    unsafe { dos::UnLock(dos_base.raw(), lock) };
    if found.is_null() {
        return Err("ObtainDataTypeA did not recognize sample".into());
    }
    let name = unsafe { CStr::from_ptr((*(*found).dtn_Header).dth_Name.cast()) }.to_string_lossy().into_owned();
    unsafe { datatypes::ReleaseDataType(datatype.raw().cast(), found) };
    if name != expected {
        return Err(format!("recognized {name}, expected {expected}"));
    }
    let object = unsafe { datatypes::NewDTObjectA(datatype.raw().cast(), path.as_ptr().cast(), DONE.as_ptr()) };
    if object.is_null() {
        return Err(format!("NewDTObjectA rejected sample, IoErr={}", unsafe { dos::IoErr(dos_base.raw()) }));
    }
    let result = check_pixels(datatype.raw().cast(), object);
    unsafe { datatypes::DisposeDTObject(datatype.raw().cast(), object) };
    result
}

fn check_pixels(base: datatypes::Base, object: *mut t::Object) -> Result<(), String> {
    let mut header = 0u32;
    let tags = [
        t::TagItem { ti_Tag: t::PDTA_BitMapHeader, ti_Data: (&mut header as *mut u32) as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    if unsafe { datatypes::GetDTAttrsA(base, object, tags.as_ptr()) } != 1 || header == 0 {
        return Err("picture header unavailable".into());
    }
    let header = unsafe { &*(header as *const t::BitMapHeader) };
    if (header.bmh_Width, header.bmh_Height) != (2, 2) {
        return Err(format!("wrong dimensions {}x{}", header.bmh_Width, header.bmh_Height));
    }
    let mut pixels = [0u8; 16];
    let mut method = t::pdtBlitPixelArray {
        MethodID: t::PDTM_READPIXELARRAY,
        pbpa_PixelData: pixels.as_mut_ptr().cast(),
        pbpa_PixelFormat: t::PBPAFMT_RGBA,
        pbpa_PixelArrayMod: 8,
        pbpa_Left: 0,
        pbpa_Top: 0,
        pbpa_Width: 2,
        pbpa_Height: 2,
    };
    if unsafe { alib::DoMethodA(object, (&mut method as *mut t::pdtBlitPixelArray).cast()) } == 0 {
        return Err("PDTM_READPIXELARRAY failed".into());
    }
    let expected = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
    for (actual, rgb) in pixels.chunks_exact(4).zip(expected) {
        if actual[..3] != rgb {
            return Err(format!("wrong RGB pixels: {pixels:?}"));
        }
    }
    Ok(())
}

fn check_broken(path: &str) -> Result<(), String> {
    let datatype = Library::open(c"datatypes.library", 39).ok_or("datatypes.library unavailable")?;
    let path = CString::new(path).map_err(|_| "invalid broken path")?;
    let object = unsafe { datatypes::NewDTObjectA(datatype.raw().cast(), path.as_ptr().cast(), DONE.as_ptr()) };
    if !object.is_null() {
        unsafe { datatypes::DisposeDTObject(datatype.raw().cast(), object) };
        return Err("truncated sample was accepted".into());
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, path, expected, broken] = args.as_slice() else {
        println!("FAIL datatypeprobe arguments: <sample> <descriptor-name> <truncated-sample>");
        return;
    };
    match check(path, expected).and_then(|()| check_broken(broken)) {
        Ok(()) => println!("PASS datatype descriptor and object"),
        Err(error) => println!("FAIL datatype descriptor: {error}"),
    }
}
