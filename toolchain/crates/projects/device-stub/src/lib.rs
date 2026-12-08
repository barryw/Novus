#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

#[amiga_device(name = "device-stub.device", version = 1, revision = 0)]
mod device {
    // Synchronous commands with no request payload need only a safe handler.
    #[command(1)] // CMD_RESET
    pub fn reset() -> i8 { 0 }

    // Add synchronous commands with distinct numbers. Return IOERR_* on
    // failure; 0 means success. Unknown commands return IOERR_NOCMD.
    // #[command(2)]
    // pub fn status() -> i8 { 0 }
}

// Full control: replace the module above with `DeviceHooks` and
// `amiga_core::export_device!(Hooks);`. Remove forbid(unsafe_code), add
// amiga-core (`default-features = false, features = ["resident"]`) and amiga-sys
// dependencies in place of amiga,
// and keep only one definition.
// Raw hooks support request data, multiple units, and custom lifecycle.
// Validate pointers and request lengths before accessing payloads.
/*
struct Hooks;
impl amiga_core::resident::DeviceHooks for Hooks {
    fn initialize(_base: *mut amiga_core::resident::DeviceContext) -> bool { true }
    fn open(_base: *mut amiga_core::resident::DeviceContext,
            _request: *mut amiga_core::resident::IORequest, unit: u32, _flags: u32) -> i8 {
        if unit == 0 { 0 } else { amiga_sys::types::IOERR_OPENFAIL as i8 }
    }
    fn close(_base: *mut amiga_core::resident::DeviceContext,
             _request: *mut amiga_core::resident::IORequest) {}
    fn expunge(_base: *mut amiga_core::resident::DeviceContext) {}
    fn begin_io(_request: *mut amiga_core::resident::IORequest) -> i8 {
        amiga_sys::types::IOERR_NOCMD as i8
    }
    fn abort_io(_request: *mut amiga_core::resident::IORequest) -> i8 {
        amiga_sys::types::IOERR_NOCMD as i8
    }
}
amiga_core::export_device!(Hooks);
*/
