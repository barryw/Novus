//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::icon::{DiskObject, IconType};

fn check(icon: &Icon) -> Result<(), amiga_sys::dos::Error> {
    let named: Option<DiskObject<'_>> = icon.GetDiskObject(c"SYS:Disk");
    let empty = icon.GetDiskObject(None).unwrap();
    let fallback = icon.GetDiskObjectNew(c"RAM:anything").unwrap();
    let blank = icon.GetDiskObjectNew(None);
    let tool = icon.GetDefDiskObject(IconType::Tool).unwrap();
    for kind in [IconType::Disk, IconType::Drawer, IconType::Project, IconType::Garbage, IconType::Device, IconType::Kick] {
        let _ = icon.GetDefDiskObject(kind);
    }
    let raw: NonNull<t::DiskObject> = tool.as_raw();
    icon.PutDiskObject(c"RAM:tool", &tool)?;
    let value: Option<&core::ffi::CStr> = icon.FindToolType(&fallback, c"PUBSCREEN");
    let matches: bool = icon.MatchToolValue(c"a|b", c"b");
    let mut buffer = [0u8; 31];
    let copy: &core::ffi::CStr = icon.BumpRevision(&mut buffer, c"tool");
    icon.DeleteDiskObject(c"RAM:tool")?;
    icon.FreeDiskObject(empty);
    let mut tool = tool;
    let fields: (u8, Option<&core::ffi::CStr>, i32, i32, i32) = (tool.do_Type(), tool.do_DefaultTool(), tool.do_CurrentX(), tool.do_CurrentY(), tool.do_StackSize());
    let entries: Vec<std::ffi::CString> = tool.do_ToolTypes().map(|entry: &core::ffi::CStr| entry.into()).collect();
    let entries: Vec<&core::ffi::CStr> = entries.iter().map(|entry| entry.as_c_str()).collect();
    let set: bool = tool.set_do_ToolTypes(&entries);
    let set: bool = tool.set_do_ToolTypes(&[c"DONOTWAIT", c"LEFT=40"]);
    let set: bool = tool.set_do_DefaultTool(c"SYS:Utilities/MultiView");
    let project: bool = tool.set_project_type();
    let set: bool = tool.set_do_DefaultTool(None);
    let set: bool = tool.set_do_DefaultTool(c"SYS:Utilities/MultiView");
    tool.set_do_CurrentX(t::NO_ICON_POSITION as i32);
    tool.set_do_CurrentY(10);
    tool.set_do_StackSize(8192);
    icon.PutDiskObject(c"RAM:tool", &tool)?;
    let value: Option<&core::ffi::CStr> = icon.FindToolType(&tool, c"LEFT");
    // SAFETY: compile-only.
    let kept = unsafe { tool.into_raw() };
    // SAFETY: compile-only.
    let taken: Option<DiskObject<'_>> = unsafe { DiskObject::from_raw(icon, kept) };
    if let (Some(v44), Some(taken)) = (icon.v44(), taken.as_ref()) {
        let size: Option<(u32, u32)> = v44.IconControlA(taken);
        v44.PutIconTagList(c"RAM:tool", taken, false)?;
        let mut colour = t::ColorRegister { red: 1, green: 2, blue: 3 };
        v44.ChangeToSelectedIconColor(&mut colour);
        let _ = v44.GetDiskObject(None);
    }
    Ok(())
}
fn main() {}
