//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::amigaguide::{AmigaGuide, Message, NewAmigaGuide};
fn check(exec: &Exec, amigaguide: &Amigaguide, name: &core::ffi::CStr) {
    let nag = NewAmigaGuide { name, pub_screen: Some(c"Workbench"), context: &[c"MAIN", c"INDEX"] };
    let Some(guide) = amigaguide.OpenAmigaGuideAsyncA(&nag) else { return };
    let guide: AmigaGuide<'_> = guide;
    let _: u32 = exec.Wait(amigaguide.AmigaGuideSignal(&guide));
    while let Some(message) = amigaguide.GetAmigaGuideMsg(&guide) {
        let message: Message<'_> = message;
        let _: (u32, u32, u32, NonNull<t::AmigaGuideMsg>) = (message.kind(), message.primary(), message.secondary(), message.as_raw());
        amigaguide.ReplyAmigaGuideMsg(message);
    }
    let _: bool = amigaguide.SetAmigaGuideContextA(&guide, 1) && amigaguide.SendAmigaGuideContextA(&guide) && amigaguide.SendAmigaGuideCmdA(&guide, c"LINK MAIN");
    // SAFETY: compile-only.
    unsafe { amigaguide.UnlockAmigaGuideBase(amigaguide.LockAmigaGuideBase(guide.as_raw().as_ptr())) };
    let _: NonNull<core::ffi::c_void> = guide.as_raw();
    amigaguide.CloseAmigaGuide(guide);
    // SAFETY: compile-only.
    let _: Option<NonNull<u8>> = unsafe { amigaguide.GetAmigaGuideString(t::HTERR_CANT_OPEN_DATABASE as i32) };
}
fn main() {}
