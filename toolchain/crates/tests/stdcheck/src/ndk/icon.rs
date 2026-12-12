//! icon.library: icons read, written and deleted in RAM:, tool types, and
//! names for copies.

use crate::Check;
use amiga_sys::icon::IconType;
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon};

pub fn check() -> Check {
    amiga_sys::dos::without_requesters(checked)
}

fn checked() -> Check {
    let Ok(icon) = Icon::open(37) else {
        println!("ndk: icon skipped");
        return Ok(());
    };
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    let free = || exec.AvailMem(t::MEMF_ANY);
    let new_empty = |line| icon.GetDiskObject(None).ok_or_else(|| {
        let io_error = Dos::open(37).ok().map(|dos| dos.IoErr());
        format!("line {line}: no empty DiskObject, IoErr {io_error:?}, free {}", free())
    });
    let name = c"RAM:novus-ndk-icon";
    // An empty icon, and an icon that is not there.
    let empty = new_empty(line!())?;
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
    ensure!(icon.PutDiskObject(&longer, &new_empty(line!())?).is_err_and(|refused| refused.code == t::ERROR_INVALID_COMPONENT_NAME as i32));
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
    if let Some(mut tool) = icon.GetDefDiskObject(IconType::Tool) {
        ensure!(tool.do_Type() == t::WBTOOL as u8);
        // The icon's own tool types and default tool, as they came.
        let own: Vec<std::ffi::CString> = tool.do_ToolTypes().map(Into::into).collect();
        let own_tool = tool.do_DefaultTool().map(std::ffi::CStr::to_owned);
        // SAFETY: the icon is live while `tool` is; two of its pointers are read.
        let own_pointers = unsafe { (tool.as_raw().as_ref().do_ToolTypes, tool.as_raw().as_ref().do_DefaultTool) };
        println!("ndk: icon: the default tool icon has {} tool types, default tool {own_tool:?}, stack {}", own.len(), tool.do_StackSize());
        // Tool types of the program's own: read back, found, replaced, emptied.
        ensure!(tool.set_do_ToolTypes(&[c"FILETYPE=text|ILBM", c"DONOTWAIT", c""]));
        ensure!(tool.do_ToolTypes().eq([c"FILETYPE=text|ILBM", c"DONOTWAIT", c""]));
        ensure!(icon.FindToolType(&tool, c"filetype") == Some(c"text|ILBM"));
        ensure!(tool.set_do_ToolTypes(&[]) && tool.do_ToolTypes().next().is_none() && icon.FindToolType(&tool, c"FILETYPE").is_none());
        // The classic merge: every entry but those set anew, then those.
        let mut merged: Vec<std::ffi::CString> = [c"DONOTWAIT", c"LEFT=1", c"(TOP=9)"].into_iter().filter(|entry| !entry.to_bytes().starts_with(b"LEFT=")).map(Into::into).collect();
        merged.extend([c"LEFT=40".into(), c"FILETYPE=text|ILBM".into()]);
        let entries: Vec<&std::ffi::CStr> = merged.iter().map(|entry| entry.as_c_str()).collect();
        ensure!(tool.set_do_ToolTypes(&entries) && tool.do_ToolTypes().eq(entries.iter().copied()));
        ensure!(tool.set_do_DefaultTool(c"SYS:Utilities/MultiView") && tool.do_DefaultTool() == Some(c"SYS:Utilities/MultiView"));
        ensure!(tool.set_do_DefaultTool(None) && tool.do_DefaultTool().is_none());
        ensure!(tool.set_do_DefaultTool(c"C:novus-ndk-tool") && tool.do_DefaultTool() == Some(c"C:novus-ndk-tool"));
        tool.set_do_StackSize(12345);
        tool.set_do_CurrentX(77);
        tool.set_do_CurrentY(t::NO_ICON_POSITION as i32);
        ensure!((tool.do_StackSize(), tool.do_CurrentX(), tool.do_CurrentY()) == (12345, 77, t::NO_ICON_POSITION as i32));
        // A write that fails leaves the icon and its tool types as they are.
        ensure!(icon.PutDiskObject(c"RAM:novus-ndk-no-such-drawer/icon", &tool).is_err() && tool.do_ToolTypes().count() == 4);
        icon.PutDiskObject(name, &tool).map_err(|refused| format!("line {}: {refused}", line!()))?;
        // Given up, the icon has its own pointers again; taken back, it is freed as it came.
        // SAFETY: from_raw below takes the icon back.
        let raw = unsafe { tool.into_raw() };
        // SAFETY: the icon is live: it was given up, not freed.
        ensure!(unsafe { (raw.as_ref().do_ToolTypes, raw.as_ref().do_DefaultTool) } == own_pointers);
        // SAFETY: icon.library made this icon, complete, and nothing else frees it.
        let tool = unsafe { amiga_sys::icon::DiskObject::from_raw(&icon, raw) }.ok_or("no memory to take the icon back")?;
        ensure!(tool.do_ToolTypes().map(std::ffi::CStr::to_owned).eq(own.iter().cloned()) && tool.do_DefaultTool().map(std::ffi::CStr::to_owned) == own_tool);
        drop(tool);
        let read = icon.GetDiskObject(name).ok_or("icon not read back")?;
        ensure!(read.do_Type() == t::WBTOOL as u8 && read.do_ToolTypes().eq(entries.iter().copied()));
        ensure!(read.do_DefaultTool() == Some(c"C:novus-ndk-tool") && (read.do_StackSize(), read.do_CurrentX(), read.do_CurrentY()) == (12345, 77, t::NO_ICON_POSITION as i32));
        let value = icon.FindToolType(&read, c"FILETYPE").ok_or("no FILETYPE")?;
        ensure!(value == c"text|ILBM");
        ensure!(icon.FindToolType(&read, c"filetype") == Some(value));
        ensure!(icon.FindToolType(&read, c"DONOTWAIT") == Some(c""));
        ensure!(icon.FindToolType(&read, c"MAXSIZE").is_none() && icon.FindToolType(&read, c"text").is_none());
        ensure!(icon.MatchToolValue(value, c"ilbm") && icon.MatchToolValue(value, c"TEXT"));
        ensure!(!icon.MatchToolValue(value, c"tex") && !icon.MatchToolValue(value, c""));
        ensure!(icon.GetDiskObjectNew(name).is_some_and(|new| new.do_ToolTypes().count() == 4));
        drop(read);
        // Read, changed, written and freed over and over: the copies go with the guard.
        let mut free_after = [0u32; 12];
        for after in &mut free_after {
            for _ in 0..16 {
                let mut again = icon.GetDiskObject(name).ok_or("icon not read back")?;
                let kept: Vec<std::ffi::CString> = again.do_ToolTypes().map(Into::into).collect();
                let kept: Vec<&std::ffi::CStr> = kept.iter().map(|entry| entry.as_c_str()).collect();
                ensure!(again.set_do_ToolTypes(&kept) && again.set_do_ToolTypes(&kept[..2]) && again.set_do_ToolTypes(&kept));
                ensure!(again.set_do_DefaultTool(c"C:novus-ndk-tool") && again.set_do_DefaultTool(c"C:novus-ndk-tool"));
                icon.PutDiskObject(name, &again).map_err(|refused| format!("line {}: {refused}", line!()))?;
            }
            *after = free();
        }
        println!("ndk: icon: free after each round of tool types: {free_after:?}");
        // A leak lowers what is free from round to round. A round with more
        // free than the others, as when a filing system has just let go of a
        // buffer, is no leak, so the later rounds are held against the least
        // of the settled ones before them.
        let settled = free_after[3..6].iter().copied().min().unwrap_or(0);
        ensure!(free_after[6..].iter().all(|&after| after + 2048 >= settled));
        // An icon file in use: Workbench opens it a moment after each write.
        {
            use amiga_sys::dos::Access;
            use std::time::{Duration, Instant};
            let info = c"RAM:novus-ndk-icon.info";
            let dos = amiga_sys::Dos::open(37).map_err(|error| error.to_string())?;
            let object = icon.GetDiskObject(name).ok_or("icon not read back")?;
            let in_use = |result: Result<(), amiga_sys::dos::Error>| result.is_err_and(|refused| refused.code == t::ERROR_OBJECT_IN_USE as i32);
            // Held for longer than the tries last: the error comes back after them.
            let held = dos.Lock(info, Access::Read).map_err(|error| error.to_string())?;
            let start = Instant::now();
            ensure!(in_use(icon.PutDiskObject(name, &object)) && in_use(icon.DeleteDiskObject(name)) && start.elapsed() >= Duration::from_secs(3));
            drop(held);
            // Held by another process for a moment: the write and the delete go through.
            for put in [true, false] {
                let (locked, ready) = std::sync::mpsc::channel();
                let holder = std::thread::spawn(move || {
                    let Ok(dos) = amiga_sys::Dos::open(37) else { return false };
                    let Ok(held) = dos.Lock(info, Access::Read) else { return false };
                    let _ = locked.send(());
                    std::thread::sleep(Duration::from_millis(400));
                    drop(held);
                    true
                });
                ensure!(ready.recv().is_ok());
                let start = Instant::now();
                let done = if put { icon.PutDiskObject(name, &object) } else { icon.DeleteDiskObject(name) };
                done.map_err(|refused| format!("line {}: {refused}", line!()))?;
                ensure!(holder.join().ok() == Some(true) && start.elapsed() >= Duration::from_millis(200));
            }
            ensure!(icon.GetDiskObject(name).is_none());
            icon.PutDiskObject(name, &object).map_err(|refused| format!("line {}: {refused}", line!()))?;
        }
        icon.DeleteDiskObject(name).map_err(|refused| format!("line {}: {refused}", line!()))?;
        ensure!(icon.GetDiskObject(name).is_none());
    } else {
        println!("ndk: icon has no default tool icon");
    }
    // An empty icon has no tool types and no default tool until it is given some.
    let mut empty = new_empty(line!())?;
    ensure!(empty.do_ToolTypes().next().is_none() && empty.do_DefaultTool().is_none() && empty.do_Type() == 0);
    ensure!(empty.set_do_ToolTypes(&[c"A=1", c"B"]) && empty.do_ToolTypes().eq([c"A=1", c"B"]) && icon.FindToolType(&empty, c"a") == Some(c"1"));
    ensure!(empty.set_do_DefaultTool(c"x") && empty.do_DefaultTool() == Some(c"x"));
    drop(empty);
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
    forgotten(&exec)
}

/// Icons forgotten, one with tool types of the guard's, are freed when the
/// handle they came from is dropped.
fn forgotten(exec: &Exec) -> Check {
    let other = Icon::open(37).map_err(|error| error.to_string())?;
    // Once first, so that what icon.library loads and keeps is not counted.
    drop(other.GetDefDiskObject(IconType::Tool));
    let before = exec.AvailMem(t::MEMF_ANY);
    for _ in 0..16 {
        let Some(mut image) = other.GetDefDiskObject(IconType::Tool).or_else(|| other.GetDiskObject(None)) else {
            return Err(format!("line {}: no icon to forget", line!()));
        };
        ensure!(image.set_do_ToolTypes(&[c"NOVUS=forgotten"]) && image.set_do_DefaultTool(c"C:novus"));
        std::mem::forget(image);
    }
    let held = exec.AvailMem(t::MEMF_ANY);
    drop(other);
    let after = exec.AvailMem(t::MEMF_ANY);
    // 16 icons with copies are well over 2 KB; about 40 bytes a listing.
    if held + 2048 > before || after + 1024 < before {
        return Err(format!("line {}: free {before} before, {held} held, {after} after the handle went", line!()));
    }
    Ok(())
}
