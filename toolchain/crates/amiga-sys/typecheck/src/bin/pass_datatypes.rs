//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::datatypes::{DTObject, DataSource, DataType};
use amiga_sys::dos::Access;
fn check(dos: &Dos, datatypes: &Datatypes) -> Result<(), amiga_sys::dos::Error> {
    let lock = dos.Lock(c"S:Startup-Sequence", Access::Read)?;
    if let Some(kind) = datatypes.ObtainDataTypeA(DataSource::File(&lock)) {
        let kind: DataType<'_> = kind;
        let _: (Option<&core::ffi::CStr>, Option<&core::ffi::CStr>, u32, u32) = (kind.name(), kind.base_name(), kind.group_id(), kind.id());
        let _: NonNull<t::DataType> = kind.as_raw();
        datatypes.ReleaseDataType(kind);
    }
    let bytes = [0u8; 64];
    // SAFETY: compile-only.
    let _ = datatypes.ObtainDataTypeA(DataSource::Memory(&bytes)).map(|kind| unsafe { kind.into_raw() });
    if let Some(object) = datatypes.NewDTObjectA(c"S:Startup-Sequence", Some(t::GID_TEXT)) {
        let object: DTObject<'_> = object;
        let methods: &[u32] = datatypes.GetDTMethods(&object);
        let _: NonNull<t::Object> = object.as_raw();
        datatypes.DisposeDTObject(object);
    }
    // SAFETY: compile-only.
    let _ = datatypes.NewDTObjectA(c"S:Startup-Sequence", None).map(|object| unsafe { object.into_raw() });
    let _: Option<u32> = datatypes.v45().map(|v45| v45.GetDTTriggerMethodDataFlags(t::STM_PAUSE));
    let _: Option<&core::ffi::CStr> = datatypes.GetDTString(t::DTERROR_UNKNOWN_DATATYPE);
    Ok(())
}
fn main() {}
