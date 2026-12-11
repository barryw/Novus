//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(nv: &Nonvolatile) -> Result<(), u16> {
    let units = [[0u8; 10]; 3];
    nv.StoreNV(c"App", c"Item", &units, true)?;
    if let Some(data) = nv.GetCopyNV(c"App", c"Item", true) {
        let _: (&[u8], usize, bool, *mut u8) = (data.as_slice(), data.len(), data.is_empty(), data.as_ptr());
        nv.FreeNVData(data);
    }
    if let Some(list) = nv.GetNVList(c"App", false) {
        for entry in list.iter() {
            let _: (&core::ffi::CStr, u32, bool) = (entry.name, entry.size, entry.protection & t::NVEF_DELETE != 0);
        }
        let _: NonNull<t::MinList> = list.as_raw();
    }
    let info: Option<t::NVInfo> = nv.GetNVInfo(true);
    let _: bool = nv.SetNVProtection(c"App", c"Item", true, true) && nv.DeleteNV(c"App", c"Item", true);
    // SAFETY: compile-only.
    let raw = nv.GetCopyNV(c"App", c"Item", true).map(|data| unsafe { data.into_raw() });
    Ok(())
}
fn main() {}
