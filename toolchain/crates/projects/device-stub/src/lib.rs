#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

#[amiga_device(name = "device-stub.device", version = 1, revision = 0)]
mod device {
    // A quick command may complete inside BeginIO, in the caller's task or an
    // interrupt: it must not wait, allocate, or call DOS.
    #[command(CMD_RESET, quick)]
    pub fn reset() -> i8 { 0 }

    // Other commands run in order on the unit's own task. Add `unit = Disk`
    // (and `units = N`) to #[amiga_device] for per-unit state. Handlers take
    // the unit, io_Offset, and io_Data as a slice, each optional, and return
    // an IOERR_* value or a Result whose Ok sets io_Actual.
    // #[command(CMD_READ)]
    // pub fn read(disk: &mut Disk, offset: u32, data: &mut [u8]) -> Result<u32, i8> {
    //     let bytes = disk.bytes.get(offset as usize..).and_then(|rest| rest.get(..data.len()));
    //     data.copy_from_slice(bytes.ok_or(IOERR_BADLENGTH)?);
    //     Ok(data.len() as u32)
    // }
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
