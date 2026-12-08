//! icon.library: icons read, written and deleted in RAM:, tool types, and
//! names for copies.

use crate::Check;
use amiga_sys::icon::IconType;
use amiga_sys::types as t;
use amiga_sys::{Exec, Icon};

pub fn check() -> Check {
    let _quiet = super::NoRequesters::new();
    let Ok(icon) = Icon::open(37) else {
        println!("ndk: icon skipped");
        return Ok(());
    };
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { exec.AvailMem(t::MEMF_ANY) };
    let name = c"RAM:novus-ndk-icon";
    let error = |error: amiga_sys::dos::Error| error.to_string();
    // An empty icon, and an icon that is not there.
    let empty = icon.GetDiskObject(None).ok_or("no empty DiskObject")?;
    ensure!(icon.FindToolType(&empty, c"ANY").is_none());
    icon.FreeDiskObject(empty);
    ensure!(icon.GetDiskObject(c"RAM:novus-ndk/no-such-icon").is_none());
    // The longest name passed on, and one byte more, which is refused before the call.
    let longest = std::ffi::CString::new("RAM:".to_owned() + &"n".repeat(amiga_sys::icon::MAX_NAME - 4)).map_err(|error| error.to_string())?;
    let longer = std::ffi::CString::new("RAM:".to_owned() + &"n".repeat(amiga_sys::icon::MAX_NAME - 3)).map_err(|error| error.to_string())?;
    ensure!(icon.GetDiskObject(&*longest).is_none() && icon.GetDiskObject(&*longer).is_none());
    let _ = icon.GetDiskObjectNew(&*longest);
    ensure!(icon.GetDiskObjectNew(&*longer).is_none());
    let _ = icon.DeleteDiskObject(&longest);
    ensure!(icon.DeleteDiskObject(&longer).is_err_and(|refused| refused.code == t::ERROR_INVALID_COMPONENT_NAME as i32));
    ensure!(icon.PutDiskObject(&longer, &icon.GetDiskObject(None).ok_or("no empty DiskObject")?).is_err_and(|refused| refused.code == t::ERROR_INVALID_COMPONENT_NAME as i32));
    // icon.library V47 reports success for an icon that is not there; older ones the DOS error.
    match icon.DeleteDiskObject(name) {
        Ok(()) => println!("ndk: icon V{} deletes a missing icon without error", icon.version()),
        Err(missing) => ensure!(missing.code == t::ERROR_OBJECT_NOT_FOUND as i32),
    }
    // Dropping frees: memory does not run down.
    let before = free();
    for _ in 0..512 {
        ensure!(icon.GetDiskObject(None).is_some());
    }
    ensure!(before.saturating_sub(free()) < 16 * 1024);
    // A default icon, written with tool types, read back and deleted.
    ensure!(icon.GetDefDiskObject(IconType::Device).is_some() || icon.version() <= 40 || icon.GetDefDiskObject(IconType::Disk).is_none());
    if let Some(tool) = icon.GetDefDiskObject(IconType::Tool) {
        // SAFETY: the icon is live while `tool` is.
        ensure!(unsafe { tool.as_raw().as_ref().do_Type } == t::WBTOOL as u8);
        let mut tool_types = [c"FILETYPE=text|ILBM".as_ptr().cast_mut().cast::<u8>(), c"DONOTWAIT".as_ptr().cast_mut().cast(), std::ptr::null_mut()];
        // SAFETY: the array is NULL-terminated and outlives its use; the icon's own array is put back before it is freed.
        let original = unsafe { std::mem::replace(&mut (*tool.as_raw().as_ptr()).do_ToolTypes, tool_types.as_mut_ptr()) };
        let written = icon.PutDiskObject(name, &tool);
        // SAFETY: as above.
        unsafe { (*tool.as_raw().as_ptr()).do_ToolTypes = original };
        written.map_err(error)?;
        drop(tool);
        let read = icon.GetDiskObject(name).ok_or("icon not read back")?;
        // SAFETY: the icon is live while `read` is.
        ensure!(unsafe { read.as_raw().as_ref().do_Type } == t::WBTOOL as u8);
        let value = icon.FindToolType(&read, c"FILETYPE").ok_or("no FILETYPE")?;
        ensure!(value == c"text|ILBM");
        ensure!(icon.FindToolType(&read, c"filetype") == Some(value));
        ensure!(icon.FindToolType(&read, c"DONOTWAIT") == Some(c""));
        ensure!(icon.FindToolType(&read, c"MAXSIZE").is_none() && icon.FindToolType(&read, c"text").is_none());
        ensure!(icon.MatchToolValue(value, c"ilbm") && icon.MatchToolValue(value, c"TEXT"));
        ensure!(!icon.MatchToolValue(value, c"tex") && !icon.MatchToolValue(value, c""));
        ensure!(icon.GetDiskObjectNew(name).is_some());
        drop(read);
        icon.DeleteDiskObject(name).map_err(error)?;
        ensure!(icon.GetDiskObject(name).is_none());
    } else {
        println!("ndk: icon has no default tool icon");
    }
    // An object with no icon gets a default one or none; an empty icon is written or refused.
    let _ = icon.GetDiskObjectNew(c"RAM:novus-ndk-no-such-object");
    let _ = icon.GetDiskObjectNew(c"RAM:");
    if let Some(blank) = icon.GetDiskObjectNew(None) {
        let _ = icon.PutDiskObject(name, &blank);
        let _ = icon.DeleteDiskObject(name);
    }
    // Names for copies: the Autodoc's examples, and a name too long for the buffer.
    #[repr(C)]
    struct Guarded {
        name: [u8; 31],
        after: [u8; 33],
    }
    let mut guarded = Guarded { name: [0xaa; 31], after: [0x55; 33] };
    for (old, new) in [
        (c"foo", c"copy_of_foo"),
        (c"copy_of_foo", c"copy_2_of_foo"),
        (c"copy_199_of_foo", c"copy_200_of_foo"),
        (c"012345678901234567890123456789", c"copy_of_0123456789012345678901"),
        (c"", c"copy_of_"),
    ] {
        let bumped = icon.BumpRevision(&mut guarded.name, old);
        // The Autodoc writes `copy_of_`; icon.library V39 and V47 write `Copy_of_`,
        // and the icon.library of Miggy1200 numbers the copy of `copy_of_foo` 1, not 2.
        // What every version must give is a name that fits and says it is a copy.
        if !bumped.to_bytes().eq_ignore_ascii_case(new.to_bytes()) {
            println!("ndk: icon version {} BumpRevision({old:?}) is {bumped:?}, not {new:?}", icon.version());
        }
        let bytes = bumped.to_bytes();
        ensure!(bytes.len() <= 30 && bytes.len() >= 8 && bytes[..4].eq_ignore_ascii_case(b"copy"));
    }
    // The Autodoc's `copy foo` becomes `copy_of_copy foo` on V37 and V39 but `Copy_2_of_foo` on V47.
    let spaced = icon.BumpRevision(&mut guarded.name, c"copy foo").to_bytes().len();
    if !(9..=16).contains(&spaced) {
        println!("ndk: icon BumpRevision of \"copy foo\" is {spaced} characters");
    }
    ensure!((8..=30).contains(&spaced));
    let long = std::ffi::CString::new("n".repeat(300)).map_err(|error| error.to_string())?;
    // 30 characters on V37 to V47; the icon.library 51 of Miggy1200 writes fewer.
    ensure!((8..=30).contains(&icon.BumpRevision(&mut guarded.name, &long).to_bytes().len()));
    let long = std::ffi::CString::new("copy_4000000000_of_".to_owned() + &"n".repeat(300)).map_err(|error| error.to_string())?;
    ensure!(icon.BumpRevision(&mut guarded.name, &long).to_bytes().len() <= 30);
    ensure!(guarded.after == [0x55; 33]);
    if let Some(v44) = icon.v44() {
        for value in [0u8, 1, 127, 128, 255] {
            let mut colour = t::ColorRegister { red: value, green: 255 - value, blue: value / 2 };
            v44.ChangeToSelectedIconColor(&mut colour);
        }
    }
    Ok(())
}
