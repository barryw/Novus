//! Private datatypesclass subclass; add format decoding in its dispatcher.
#![no_std]

use amiga_core::resident::ClassHooks;
use amiga_sys::types as t;

struct Example;

impl ClassHooks for Example {
    const SUPERCLASS: &'static core::ffi::CStr = c"datatypesclass";
    const DEPENDENCY: Option<&'static core::ffi::CStr> = Some(c"datatypes.library");
    // Give public datatypes a stable class ID before installing in DEVS:Datatypes.
    // const CLASS_ID: Option<&'static core::ffi::CStr> = Some(c"myformat.datatype");

    unsafe fn dispatch(class: *mut t::IClass, object: t::APTR, message: t::Msg) -> u32 {
        if message.is_null() {
            return 0;
        }
        if unsafe { (*message).MethodID } == 0x8000_4d47 {
            return 42;
        }
        unsafe { amiga_core::resident::super_method(class, object, message) }
    }

    // Optional: called before each successful OpenLibrary and each CloseLibrary.
    // fn open(_class: *mut t::IClass) -> bool { true }
    // fn close(_class: *mut t::IClass) {}

    // Optional example: retain dos.library for future OM_NEW format decoding.
    // Remove /* and */ to enable. Actual decoding belongs in dispatch above.
    /*
    fn initialize(class: *mut t::IClass) -> bool {
        let dos = unsafe {
            amiga_sys::exec::OpenLibrary(
                amiga_sys::exec_base(), c"dos.library".as_ptr().cast(), 37)
        };
        if dos.is_null() { return false; }
        unsafe { (*class).cl_UserData = dos as u32 };
        true
    }

    fn expunge(user_data: u32) {
        if user_data != 0 {
            unsafe {
                amiga_sys::exec::CloseLibrary(
                    amiga_sys::exec_base(), user_data as *mut t::Library)
            };
        }
    }
    */
}

amiga_core::export_class!(Example);
