//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Iffparse, Rexxsyslib};
use amiga_sys::dos::OpenMode;
use amiga_sys::iffparse::{Chunk, Control, Error, Mode};
use amiga_sys::locale::Collation;
use core::ptr::NonNull;

fn hotkey(commodities: &Commodities) -> Result<t::IX, i32> {
    let mut ix = t::IX { ix_Version: 0, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };
    commodities.ParseIX(c"ctrl alt f1", &mut ix)?;
    Ok(ix)
}

fn objects(commodities: &Commodities, event: &t::InputEvent, ix: &t::IX) {
    // SAFETY: compile-only.
    unsafe {
        let filter: Option<NonNull<t::CxObj>> = commodities.CreateCxObj(t::CX_FILTER, c"ctrl alt f1".as_ptr() as i32, 0);
        commodities.SetFilterIX(filter, ix);
        commodities.DeleteCxObjAll(filter);
        if let Some(v38) = commodities.v38() {
            let _: bool = v38.MatchIX(event, ix);
        }
    }
}

fn main() {
    let _ = (hotkey as fn(_) -> _, objects as fn(_, _, _));
}
