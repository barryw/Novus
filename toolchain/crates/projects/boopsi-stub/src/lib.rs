//! Private imageclass subclass returned by a resident class library.
#![no_std]

use amiga_core::resident::ClassHooks;
use amiga_sys::types as t;

struct Example;

impl ClassHooks for Example {
    const SUPERCLASS: &'static core::ffi::CStr = c"imageclass";

    // Set CLASS_ID for a public class. Intuition registers it on load.
    // const CLASS_ID: Option<&'static core::ffi::CStr> = Some(c"myimage.class");
    // Open this library before MakeClass when subclass comes from it.
    // const DEPENDENCY: Option<&'static core::ffi::CStr> = Some(c"other.library");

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

    // Optional example: hold graphics.library for the life of an image class.
    // Remove /* and */ to enable. Shared code creates and frees the class.
    /*
    fn initialize(class: *mut t::IClass) -> bool {
        let graphics = unsafe {
            amiga_sys::exec::OpenLibrary(
                amiga_sys::exec_base(), c"graphics.library".as_ptr().cast(), 37)
        };
        if graphics.is_null() { return false; }
        unsafe { (*class).cl_UserData = graphics as u32 };
        true
    }

    fn open(class: *mut t::IClass) -> bool {
        unsafe { (*class).cl_UserData != 0 }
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
