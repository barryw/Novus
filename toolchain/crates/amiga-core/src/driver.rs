//! Load a device resident from a DOS load file into exec's device list.

use super::{Dos, baddr, is_ram};
use amiga_sys::{self as sys, exec_base, types as t};
use core::ffi::CStr;
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Why a load file could not become a registered exec device.
pub enum DriverLoadError {
    /// AmigaDOS could not load the file.
    Load,
    /// No resident marker was found in the loaded hunks.
    NoResident,
    /// Resident marker did not identify a device.
    NotDevice,
    /// Device resident name failed validation.
    InvalidName,
    /// Exec did not register the resident after initialization.
    Init,
}

impl fmt::Display for DriverLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Load => "could not load device file",
            Self::NoResident => "no resident in device file",
            Self::NotDevice => "resident is not a device",
            Self::InvalidName => "device resident has invalid name",
            Self::Init => "device resident did not register",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Validated, NUL-free ASCII name from a loaded device resident.
pub struct DriverName {
    bytes: [u8; 64],
    len: usize,
}

impl DriverName {
    /// Borrows the device name without a trailing NUL.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

struct LoadedSeg<'a> {
    dos: &'a Dos,
    ptr: t::BPTR,
}

impl Drop for LoadedSeg<'_> {
    fn drop(&mut self) {
        // SAFETY: LoadSeg returned this seglist and exec has not taken ownership.
        unsafe { sys::UnLoadSeg(self.dos.base(), self.ptr) }
    }
}

/// Checks exec's resident device list without opening or probing any unit.
pub fn is_device_resident(name: &CStr) -> bool {
    // SAFETY: Forbid keeps the exec device list stable until Permit.
    unsafe {
        let base = exec_base();
        sys::Forbid(base);
        let list = &raw mut (*(base as *mut t::ExecBase)).DeviceList;
        let found = !sys::FindName(base, list, name.as_ptr().cast()).is_null();
        sys::Permit(base);
        found
    }
}

fn resident_name(resident: *const t::Resident) -> Result<DriverName, DriverLoadError> {
    let mut bytes = [0; 64];
    // SAFETY: Resident pointer was found inside a LoadSeg allocation; each name
    // byte is checked against exec memory before dereference.
    unsafe {
        let p = (*resident).rt_Name.cast::<u8>();
        for (i, byte) in bytes.iter_mut().enumerate() {
            if !is_ram(p.wrapping_add(i)) {
                return Err(DriverLoadError::InvalidName);
            }
            let value = *p.wrapping_add(i);
            if value == 0 {
                if i == 0 {
                    return Err(DriverLoadError::InvalidName);
                }
                return Ok(DriverName { bytes, len: i });
            }
            if !value.is_ascii_graphic() {
                return Err(DriverLoadError::InvalidName);
            }
            *byte = value;
        }
    }
    Err(DriverLoadError::InvalidName)
}

impl Dos {
    /// Loads a device binary and initializes its device resident once.
    /// Successful initialization transfers the loaded seglist to exec.
    pub fn load_device_driver(&self, path: &CStr) -> Result<DriverName, DriverLoadError> {
        // SAFETY: path is NUL-terminated; LoadedSeg unloads every rejected image.
        let ptr = unsafe { sys::LoadSeg(self.base(), path.as_ptr().cast()) };
        if ptr.is_null() {
            return Err(DriverLoadError::Load);
        }
        let seg = LoadedSeg { dos: self, ptr };
        let mut cur = ptr;
        let mut resident = core::ptr::null();
        let mut any = false;
        // Compiler-generated device files can contain hundreds of small hunks.
        for _ in 0..4096 {
            if cur.is_null() {
                break;
            }
            let header = baddr::<i32>(cur.0 as u32);
            if !is_ram(header) || !is_ram(header.wrapping_sub(1)) {
                break;
            }
            // SAFETY: DOS LoadSeg created segment header and data allocation.
            let total = unsafe { *header.wrapping_sub(1) as usize };
            if !(8..=16 * 1024 * 1024).contains(&total) {
                break;
            }
            let data = header.wrapping_add(1).cast::<u8>();
            let len = total - 8;
            for offset in (0..len.saturating_sub(25)).step_by(2) {
                // SAFETY: offset lies within this loaded segment's data area.
                let p = data.wrapping_add(offset);
                if !is_ram(p) || !is_ram(p.wrapping_add(25)) {
                    break;
                }
                let marker = unsafe { u16::from_be_bytes([*p, *p.wrapping_add(1)]) };
                if marker != 0x4afc {
                    continue;
                }
                let tag = unsafe {
                    u32::from_be_bytes([
                        *p.wrapping_add(2),
                        *p.wrapping_add(3),
                        *p.wrapping_add(4),
                        *p.wrapping_add(5),
                    ])
                };
                if tag != p as u32 {
                    continue;
                }
                any = true;
                if unsafe { *p.wrapping_add(12) } == t::NT_DEVICE as u8 {
                    resident = p.cast::<t::Resident>();
                    break;
                }
            }
            if !resident.is_null() {
                break;
            }
            cur = t::BPTR(unsafe { *header });
        }
        if resident.is_null() {
            return Err(if any {
                DriverLoadError::NotDevice
            } else {
                DriverLoadError::NoResident
            });
        }
        let name = resident_name(resident)?;
        let c_name = CStr::from_bytes_with_nul(&name.bytes[..=name.len])
            .map_err(|_| DriverLoadError::InvalidName)?;
        if is_device_resident(c_name) {
            return Ok(name);
        }
        // SAFETY: resident is within LoadSeg memory; exec takes ownership of
        // seglist during initialization, even if registration fails midway.
        unsafe { sys::InitResident(exec_base(), resident, ptr.0 as u32) };
        core::mem::forget(seg);
        if !is_device_resident(c_name) {
            return Err(DriverLoadError::Init);
        }
        Ok(name)
    }
}
