//! nonvolatile.library: the reviewed methods of `amiga_sys::Nonvolatile`.

use amiga_sys::types as t;
use amiga_sys::Nonvolatile;

const APP: &std::ffi::CStr = c"NovusNdkCheck";
const ITEM: &std::ffi::CStr = c"item";

pub fn check() -> crate::Check {
    let Ok(nv) = Nonvolatile::open(40) else {
        println!("skipped");
        return Ok(());
    };
    let bad_name = t::NVERR_BADNAME as u16;
    let unit = [[7u8; 10]];

    // Names the Autodoc forbids never reach the library.
    let long = c"a-name-of-thirty-two-characters!!";
    for name in [c"", c"a/b", c"a:b", long] {
        ensure!(nv.GetCopyNV(name, ITEM, true).is_none() && nv.GetCopyNV(APP, name, true).is_none());
        ensure!(nv.StoreNV(name, ITEM, &unit, true) == Err(bad_name) && nv.StoreNV(APP, name, &unit, true) == Err(bad_name));
        ensure!(!nv.DeleteNV(name, ITEM, true) && !nv.DeleteNV(APP, name, true));
        ensure!(!nv.SetNVProtection(name, ITEM, true, true) && !nv.SetNVProtection(APP, name, false, true));
        ensure!(nv.GetNVList(name, true).is_none());
    }
    ensure!(nv.StoreNV(APP, ITEM, &[], true) == Err(t::NVERR_FAIL as u16));

    // Off a CD32 the library stores on disk, in the place a file on some
    // volume names (RAM: is not searched): without one, name a directory in
    // RAM: for the length of this check.
    let mut made = Vec::new();
    if nv.GetNVInfo(true).is_none_or(|info| info.nvi_MaxStorage == 0) {
        let mut path = "SYS:".to_string();
        for directory in ["prefs", "/env-archive", "/sys"] {
            path.push_str(directory);
            if std::fs::metadata(&path).is_err() && std::fs::create_dir(&path).is_ok() {
                made.push(path.clone());
            }
        }
        path.push_str("/nv_location");
        if std::fs::metadata(&path).is_err() && std::fs::write(&path, "RAM:nonvolatile\n").is_ok() {
            made.push(path);
            if std::fs::create_dir("RAM:nonvolatile").is_ok() {
                made.push("RAM:nonvolatile".to_string());
            }
        }
    }
    let result = storage(&nv);
    drop(nv);
    for path in made.iter().rev() {
        let _ = if path.ends_with("nv_location") { std::fs::remove_file(path) } else { std::fs::remove_dir_all(path) };
    }
    result
}

fn storage(nv: &Nonvolatile) -> crate::Check {
    let Some(info) = nv.GetNVInfo(true).filter(|info| info.nvi_MaxStorage != 0) else {
        println!("ndk: nonvolatile: no storage");
        ensure!(nv.StoreNV(APP, ITEM, &[[7u8; 10]], true).is_err());
        ensure!(nv.GetCopyNV(APP, ITEM, true).is_none() && !nv.DeleteNV(APP, ITEM, true));
        return Ok(());
    };
    println!("ndk: nonvolatile: storage {} free {}", info.nvi_MaxStorage, info.nvi_FreeStorage);
    ensure!(info.nvi_FreeStorage <= info.nvi_MaxStorage);

    // An item that is not there.
    ensure!(nv.GetCopyNV(APP, c"missing", true).is_none());
    ensure!(!nv.DeleteNV(APP, c"missing", true) && !nv.SetNVProtection(APP, c"missing", true, true));

    // Store, read back, list.
    let mut units = [[0u8; 10]; 2];
    for (index, byte) in units.as_flattened_mut().iter_mut().enumerate() {
        *byte = index as u8 + 1;
    }
    ensure!(nv.StoreNV(APP, ITEM, &units, true) == Ok(()));
    let data = nv.GetCopyNV(APP, ITEM, true).ok_or("stored item not found")?;
    println!("ndk: nonvolatile: 20 bytes stored, {} read", data.len());
    ensure!(data.len() == 20 && !data.is_empty() && data.as_slice() == units.as_flattened());
    nv.FreeNVData(data);
    let entry = |nv: &Nonvolatile| -> Option<(u32, u32)> {
        let list = nv.GetNVList(APP, true)?;
        list.iter().find(|entry| entry.name == ITEM).map(|entry| (entry.size, entry.protection))
    };
    let (size, protection) = entry(nv).ok_or("stored item not listed")?;
    println!("ndk: nonvolatile: listed size {size} protection {protection:#x}");
    // The NDK gives no unit for nve_Size: version 47 counts tens of bytes.
    ensure!(protection & t::NVEF_DELETE == 0 && size == 2);
    ensure!(nv.GetNVList(c"NovusNoSuchApp", true).is_some_and(|list| list.iter().next().is_none()));

    // Guards free what they hold.
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) } as i64;
    let before = free();
    for _ in 0..40 {
        ensure!(nv.GetCopyNV(APP, ITEM, true).is_some() && nv.GetNVList(APP, true).is_some() && nv.GetNVInfo(true).is_some());
    }
    let lost = before - free();
    println!("ndk: nonvolatile: {lost} bytes less after 40 rounds");
    ensure!(lost < 4096);
    // Copies and lists forgotten are freed when the handle they came from is dropped.
    let second = Nonvolatile::open(40).map_err(|error| error.to_string())?;
    super::exit::forgotten("nonvolatile copies", second, 100, |nv| nv.GetCopyNV(APP, ITEM, true).map(std::mem::forget).is_some())?;
    let second = Nonvolatile::open(40).map_err(|error| error.to_string())?;
    super::exit::forgotten("nonvolatile lists", second, 100, |nv| nv.GetNVList(APP, true).map(std::mem::forget).is_some())?;

    // Delete protection, then removal.
    ensure!(nv.SetNVProtection(APP, ITEM, true, true));
    ensure!(entry(nv).is_some_and(|(_, protection)| protection & t::NVEF_DELETE != 0));
    ensure!(!nv.DeleteNV(APP, ITEM, true));
    ensure!(nv.SetNVProtection(APP, ITEM, false, true));
    ensure!(entry(nv).is_some_and(|(_, protection)| protection & t::NVEF_DELETE == 0));
    ensure!(nv.DeleteNV(APP, ITEM, true));
    ensure!(nv.GetCopyNV(APP, ITEM, true).is_none() && entry(nv).is_none());
    Ok(())
}
