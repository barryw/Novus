use amiga_core::{Dos, Library};
use amiga_sys::{alib, datatypes, dos, types as t};

fn check(path: &str) -> Result<(), String> {
    let dos_base = Dos::startup().ok_or("dos.library unavailable")?;
    let datatype =
        Library::open(c"datatypes.library", 39).ok_or("datatypes.library unavailable")?;
    let path = std::ffi::CString::new(path).map_err(|_| "invalid path")?;
    let tags = [t::TagItem {
        ti_Tag: t::TAG_DONE,
        ti_Data: 0,
    }];
    let lock = unsafe { dos::Lock(dos_base.raw(), path.as_ptr().cast(), t::SHARED_LOCK) };
    if lock.is_null() {
        return Err("QOI fixture unavailable".into());
    }
    let identified = unsafe {
        datatypes::ObtainDataTypeA(
            datatype.raw().cast(),
            t::DTST_FILE,
            lock.0 as usize as t::APTR,
            tags.as_ptr(),
        )
    };
    unsafe { dos::UnLock(dos_base.raw(), lock) };
    if identified.is_null() {
        return Err(format!("descriptor missed QOI, IoErr={}", unsafe {
            dos::IoErr(dos_base.raw())
        }));
    }
    let name = unsafe { std::ffi::CStr::from_ptr((*(*identified).dtn_Header).dth_Name.cast()) };
    let matched = name.to_bytes() == b"qoi";
    unsafe { datatypes::ReleaseDataType(datatype.raw().cast(), identified) };
    if !matched {
        return Err(format!("identified {name:?} instead of qoi"));
    }
    let object = unsafe {
        datatypes::NewDTObjectA(datatype.raw().cast(), path.as_ptr().cast(), tags.as_ptr())
    };
    if object.is_null() {
        return Err(format!(
            "NewDTObjectA rejected QOI image, IoErr={}",
            unsafe { dos::IoErr(dos_base.raw()) }
        ));
    }
    let result = check_object(datatype.raw().cast(), object);
    unsafe { datatypes::DisposeDTObject(datatype.raw().cast(), object) };
    result
}

fn check_bad(path: &str) -> Result<(), String> {
    let datatype =
        Library::open(c"datatypes.library", 39).ok_or("datatypes.library unavailable")?;
    let path = std::ffi::CString::new(path).map_err(|_| "invalid path")?;
    let tags = [t::TagItem {
        ti_Tag: t::TAG_DONE,
        ti_Data: 0,
    }];
    let object = unsafe {
        datatypes::NewDTObjectA(datatype.raw().cast(), path.as_ptr().cast(), tags.as_ptr())
    };
    if !object.is_null() {
        unsafe { datatypes::DisposeDTObject(datatype.raw().cast(), object) };
        return Err("truncated QOI was accepted".into());
    }
    Ok(())
}

fn check_object(base: datatypes::Base, object: *mut t::Object) -> Result<(), String> {
    let mut header = 0u32;
    let tags = [
        t::TagItem {
            ti_Tag: t::PDTA_BitMapHeader,
            ti_Data: (&mut header as *mut u32) as u32,
        },
        t::TagItem {
            ti_Tag: t::TAG_DONE,
            ti_Data: 0,
        },
    ];
    if unsafe { datatypes::GetDTAttrsA(base, object, tags.as_ptr()) } != 1 || header == 0 {
        return Err("picture header unavailable".into());
    }
    let header = unsafe { &*(header as *const t::BitMapHeader) };
    if (header.bmh_Width, header.bmh_Height) != (2, 2) {
        return Err(format!(
            "wrong dimensions {}x{}",
            header.bmh_Width, header.bmh_Height
        ));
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
    let read = unsafe { alib::DoMethodA(object, (&mut method as *mut _) as t::Msg) };
    if read == 0 {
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let [_, path, bad] = args.as_slice() else {
        println!("FAIL qoiprobe arguments");
        return;
    };
    match check(path).and_then(|()| check_bad(bad)) {
        Ok(()) => println!("PASS QOI datatype pixels"),
        Err(error) => println!("FAIL QOI datatype: {error}"),
    }
}
