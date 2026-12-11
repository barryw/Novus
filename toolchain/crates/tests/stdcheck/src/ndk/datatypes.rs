//! datatypes.library: the reviewed methods and `safe` vectors of `amiga_sys::Datatypes`.

use amiga_sys::datatypes::DataSource;
use amiga_sys::dos::Access;
use amiga_sys::types as t;
use amiga_sys::{Datatypes, Dos};

const NAME: &std::ffi::CStr = c"RAM:novus-ndk-datatypes.txt";
const TEXT: &[u8] = b"Plain text for datatypes.library to recognise.\nA second line of it.\n";

pub fn check() -> crate::Check {
    let Ok(datatypes) = Datatypes::open(40) else {
        println!("skipped");
        return Ok(());
    };
    let dos = Dos::open(37).map_err(|error| error.to_string())?;
    std::fs::write("RAM:novus-ndk-datatypes.txt", TEXT).map_err(|error| error.to_string())?;
    let result = examine(&dos, &datatypes);
    let _ = std::fs::remove_file("RAM:novus-ndk-datatypes.txt");
    result
}

fn examine(dos: &Dos, datatypes: &Datatypes) -> crate::Check {
    let dos_error = |error: amiga_sys::dos::Error| error.to_string();
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) } as i64;

    // The type of a file, through a lock that stays ours.
    let lock = dos.Lock(NAME, Access::Read).map_err(dos_error)?;
    let kind = datatypes.ObtainDataTypeA(DataSource::File(&lock)).ok_or("ObtainDataTypeA failed for a text file")?;
    println!("ndk: datatypes: text file is {:?} ({:?}), group {:#x}, id {:#x}", kind.name(), kind.base_name(), kind.group_id(), kind.id());
    ensure!(kind.group_id() == t::GID_TEXT && kind.name().is_some() && kind.base_name().is_some());
    let file_id = kind.id();
    datatypes.ReleaseDataType(kind);
    let before = free();
    for _ in 0..50 {
        ensure!(datatypes.ObtainDataTypeA(DataSource::File(&lock)).is_some());
    }
    let lost = before - free();
    println!("ndk: datatypes: {lost} bytes less after 50 descriptors");
    ensure!(lost < 2048);
    // The lock was neither released nor kept: it unlocks once, and the file can then be locked exclusively.
    dos.UnLock(lock);
    drop(dos.Lock(NAME, Access::Write).map_err(dos_error)?);
    let directory = dos.Lock(c"RAM:", Access::Read).map_err(dos_error)?;
    let kind = datatypes.ObtainDataTypeA(DataSource::File(&directory));
    println!("ndk: datatypes: a directory is {:?}", kind.as_ref().map(|kind| kind.name()));
    drop(kind);
    drop(directory);

    // The same bytes in memory, from version 44.
    ensure!(datatypes.ObtainDataTypeA(DataSource::Memory(&[])).is_none());
    let kind = datatypes.ObtainDataTypeA(DataSource::Memory(TEXT));
    ensure!(kind.is_some() == (datatypes.version() >= 44));
    if let Some(kind) = kind {
        ensure!(kind.group_id() == t::GID_TEXT && kind.id() == file_id);
    }

    // Objects: the wrong group and a missing file are refused.
    ensure!(datatypes.NewDTObjectA(NAME, Some(t::GID_PICTURE)).is_none());
    ensure!(dos.IoErr() == t::ERROR_OBJECT_WRONG_TYPE as i32);
    ensure!(datatypes.NewDTObjectA(c"RAM:novus-no-such-file", None).is_none());
    let object = datatypes.NewDTObjectA(NAME, Some(t::GID_TEXT)).ok_or_else(|| format!("NewDTObjectA failed: {}", dos.IoErr()))?;
    let methods = datatypes.GetDTMethods(&object);
    println!("ndk: datatypes: text object has methods {methods:x?}");
    ensure!(!methods.contains(&!0) && methods.contains(&t::DTM_COPY) && methods.contains(&t::DTM_WRITE));
    datatypes.DisposeDTObject(object);
    for _ in 0..3 {
        ensure!(datatypes.NewDTObjectA(NAME, None).is_some());
    }
    let before = free();
    for _ in 0..20 {
        ensure!(datatypes.NewDTObjectA(NAME, None).is_some());
    }
    let lost = before - free();
    println!("ndk: datatypes: {lost} bytes less after 20 objects");
    ensure!(lost < 4096);
    // Descriptors and objects forgotten are released when the handle they
    // came from is dropped; an object still there would hold the file.
    {
        let lock = dos.Lock(NAME, Access::Read).map_err(dos_error)?;
        let second = Datatypes::open(40).map_err(|error| error.to_string())?;
        super::exit::forgotten("datatypes descriptors", second, 100, |datatypes| datatypes.ObtainDataTypeA(DataSource::File(&lock)).map(std::mem::forget).is_some())?;
    }
    let second = Datatypes::open(40).map_err(|error| error.to_string())?;
    super::exit::forgotten("datatypes objects", second, 100, |datatypes| datatypes.NewDTObjectA(NAME, None).map(std::mem::forget).is_some())?;
    // A disposed object holds the file no longer.
    drop(dos.Lock(NAME, Access::Write).map_err(dos_error)?);

    // Trigger method data kinds exist from version 45.
    if let Some(v45) = datatypes.v45() {
        ensure!(v45.GetDTTriggerMethodDataFlags(t::STM_COMMAND) == t::STMD_STRPTR);
        ensure!(v45.GetDTTriggerMethodDataFlags((t::STM_USER + 20) | t::STMD_ULONG) == t::STMD_ULONG);
        ensure!(v45.GetDTTriggerMethodDataFlags(t::STM_PAUSE) == t::STMD_VOID);
    }

    // Strings: only the numbers the header defines for this version are passed on.
    let text = datatypes.GetDTString(t::DTERROR_UNKNOWN_DATATYPE).ok_or("no string for DTERROR_UNKNOWN_DATATYPE")?;
    println!("ndk: datatypes: string 2000 is {text:?}");
    ensure!(!text.is_empty());
    let mut found = 0;
    for id in (0..4096).chain([i32::MAX as u32, i32::MIN as u32, u32::MAX, u32::MAX - 1]) {
        let defined = (2000..=2009).contains(&id) && id != t::DTERROR_Reserved || (2100..=2103).contains(&id);
        let text = datatypes.GetDTString(id);
        ensure!(defined || text.is_none());
        found += u32::from(text.is_some());
    }
    println!("ndk: datatypes: {found} of 14 defined string numbers have a string");
    ensure!(datatypes.GetDTString(t::DTERROR_NOT_AVAILABLE).is_some() == (datatypes.version() >= 44));
    ensure!(datatypes.GetDTString(t::DTMSG_TYPE_OFFSET + t::DTF_IFF).is_some());
    Ok(())
}
