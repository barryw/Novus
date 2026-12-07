//! dos.library: the reviewed methods beyond the core in `ndk_handles`, and
//! the vectors the review table marks safe. Works in `RAM:` only.

use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, Error, OpenMode, SeekFrom};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec};
use std::ffi::CStr;

const fn code(code: u32) -> Error {
    Error { code: code as i32 }
}

/// Free memory, which a loop that leaks would use up.
fn free() -> u32 {
    // SAFETY: AvailMem takes any requirements and ExecBase is valid.
    unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) }
}

pub fn check() -> crate::Check {
    let Ok(dos) = Dos::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let failed = |error: Error| error.to_string();
    ensure!(Error::NO_STREAM.to_string() == "the process has no input or output stream");

    // Left from a run that did not finish.
    for name in [c"RAM:ndkdos/a", c"RAM:ndkdos/b", c"RAM:ndkdos/args", c"RAM:ndkdos/sub", c"RAM:ndkdos"] {
        let _ = dos.SetProtection(name, 0);
        let _ = dos.DeleteFile(name);
    }


    // The vectors marked safe.
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    ensure!(dos.MaxCli() >= 1);
    exec.SetSignal(t::SIGBREAKF_CTRL_F, t::SIGBREAKF_CTRL_F);
    ensure!(dos.CheckSignal(t::SIGBREAKF_CTRL_F as i32) == t::SIGBREAKF_CTRL_F as i32);
    ensure!(dos.CheckSignal(t::SIGBREAKF_CTRL_F as i32) == 0);
    ensure!(dos.CheckSignal(0) == 0);

    println!("ndk: dos directories");
    let created = dos.CreateDir(c"RAM:ndkdos").map_err(failed)?;
    ensure!(dos.CreateDir(c"RAM:ndkdos").err() == Some(code(t::ERROR_OBJECT_EXISTS)));
    // CreateDir's lock is exclusive: it has no duplicate.
    ensure!(dos.DupLock(&created).is_err());
    dos.UnLock(created);
    let directory = dos.Lock(c"RAM:ndkdos", Access::Read).map_err(failed)?;
    let copy = dos.DupLock(&directory).map_err(failed)?;
    ensure!(copy.as_raw() != directory.as_raw());
    ensure!(dos.SameLock(&copy, &directory) == Ok(t::LOCK_SAME as i32));
    let _ = dos.SameDevice(&copy, &directory);
    let root = dos.ParentDir(&directory).ok_or("ParentDir of a directory in the root")?;
    ensure!(dos.SameLock(&root, &directory) == Ok(t::LOCK_SAME_VOLUME as i32));
    ensure!(dos.ParentDir(&root).is_none());
    let mut name = [0u8; 64];
    ensure!(dos.NameFromLock(&directory, &mut name).map_err(failed)?.to_bytes().ends_with(b":ndkdos"));
    ensure!(dos.NameFromLock(&directory, &mut name[..4]).err() == Some(code(t::ERROR_LINE_TOO_LONG)));
    ensure!(dos.NameFromLock(&directory, &mut []).err() == Some(code(t::ERROR_LINE_TOO_LONG)));
    let volume = dos.Info(&directory).map_err(failed)?;
    ensure!(volume.id_DiskState == t::ID_VALIDATED as i32 && volume.id_BytesPerBlock > 0);
    ensure!(dos.IsFileSystem(c"RAM:"));
    drop((copy, root));

    println!("ndk: dos buffered files");
    let file = dos.Open(c"RAM:ndkdos/a", OpenMode::New).map_err(failed)?;
    dos.FPuts(&file, c"first line\n").map_err(failed)?;
    dos.FPutC(&file, b'2').map_err(failed)?;
    dos.FPutC(&file, b'\n').map_err(failed)?;
    ensure!(dos.FWrite(&file, b"abcdefgh", 3) == 2);
    ensure!(dos.FWrite(&file, b"abc", 0) == 0 && dos.FWrite(&file, b"ab", 3) == 0);
    dos.Flush(&file).map_err(failed)?;
    dos.Close(file).map_err(failed)?;
    ensure!(dos.Rename(c"RAM:ndkdos/a", c"RAM:ndkdos/b") == Ok(()));
    ensure!(dos.Rename(c"RAM:ndkdos/a", c"RAM:ndkdos/b") == Err(code(t::ERROR_OBJECT_NOT_FOUND)));

    let file = dos.Open(c"RAM:ndkdos/b", OpenMode::Old).map_err(failed)?;
    // A canary after the buffer: FGets before V39 writes one byte more than it is told.
    let mut line = [0xaau8; 8];
    ensure!(dos.FGets(&file, &mut line[..5]).map_err(failed)?.map(CStr::to_bytes) == Some(&b"firs"[..]));
    ensure!(line[5..] == [0xaa; 3]);
    ensure!(dos.FGets(&file, &mut line[..2]).map_err(failed)?.map(CStr::to_bytes) == Some(&b"t"[..]));
    ensure!(line[2..] == [b'r', b's', 0, 0xaa, 0xaa, 0xaa]);
    ensure!(dos.FGets(&file, &mut line[..1]).err() == Some(code(t::ERROR_LINE_TOO_LONG)));
    ensure!(dos.FGets(&file, &mut []).err() == Some(code(t::ERROR_LINE_TOO_LONG)));
    let mut line = [0u8; 32];
    let rest = dos.FGets(&file, &mut line).map_err(failed)?.ok_or("FGets: end of file")?;
    ensure!(rest.to_bytes().ends_with(b" line\n"));
    ensure!(dos.FGetC(&file) == Some(b'2'));
    ensure!(dos.UnGetC(&file, None) && dos.FGetC(&file) == Some(b'2'));
    ensure!(dos.UnGetC(&file, Some(b'7')) && dos.FGetC(&file) == Some(b'7'));
    ensure!(dos.FGetC(&file) == Some(b'\n'));
    let mut blocks = [0u8; 16];
    ensure!(dos.FRead(&file, &mut blocks, 3) == 2 && &blocks[..6] == b"abcdef");
    ensure!(dos.FRead(&file, &mut blocks, 0) == 0 && dos.FRead(&file, &mut blocks, 17) == 0);
    ensure!(dos.FGetC(&file).is_none());
    ensure!(dos.FGets(&file, &mut line) == Ok(None));
    dos.Flush(&file).map_err(failed)?;

    println!("ndk: dos open files");
    let info = dos.ExamineFH(&file).map_err(failed)?;
    ensure!(info.fib_Size == 19 && info.fib_DirEntryType < 0);
    ensure!(info.as_raw().as_ptr() as usize % 4 == 0);
    ensure!(dos.NameFromFH(&file, &mut name).map_err(failed)?.to_bytes().ends_with(b":ndkdos/b"));
    let parent = dos.ParentOfFH(&file).map_err(failed)?;
    ensure!(dos.SameLock(&parent, &directory) == Ok(t::LOCK_SAME as i32));
    let lock = dos.DupLockFromFH(&file).map_err(failed)?;
    // A lock on a file is not one ExNext can continue from.
    let mut info = dos.Examine(&lock).map_err(failed)?;
    ensure!(dos.ExNext(&lock, &mut info) == Err(code(t::ERROR_OBJECT_WRONG_TYPE)));
    drop(info);
    let second = dos.OpenFromLock(lock).map_err(|(error, _)| failed(error))?;
    let mut start = [0u8; 5];
    ensure!(dos.Read(&second, &mut start) == Ok(5) && &start == b"first");
    drop((second, parent));
    dos.Close(file).map_err(failed)?;
    // A directory cannot be opened: the lock comes back.
    let sub = dos.CreateDir(c"RAM:ndkdos/sub").map_err(failed)?;
    match dos.OpenFromLock(sub) {
        Ok(_) => return Err("OpenFromLock opened a directory".into()),
        Err((_, sub)) => ensure!(dos.SameLock(&sub, &directory) == Ok(t::LOCK_SAME_VOLUME as i32)),
    }
    ensure!(dos.DeleteFile(c"RAM:ndkdos/sub") == Ok(()));

    let file = dos.Open(c"RAM:ndkdos/b", OpenMode::Old).map_err(failed)?;
    ensure!(dos.SetFileSize(&file, 12, SeekFrom::Beginning) == Ok(12));
    ensure!(dos.SetFileSize(&file, -2, SeekFrom::End) == Ok(10));
    // Seek: a position outside the file is an error and not a position, with
    // the V37 filing systems too, and a seek that works is not taken for one.
    let seeks = [
        dos.Seek(&file, 4, SeekFrom::Beginning).map(|_| 0),
        dos.Seek(&file, 0, SeekFrom::End),
        dos.Seek(&file, 11, SeekFrom::Beginning),
        dos.Seek(&file, 0, SeekFrom::Current),
        dos.Seek(&file, 1, SeekFrom::End),
        dos.Seek(&file, 0, SeekFrom::Current),
        dos.Seek(&file, -1, SeekFrom::Beginning),
        dos.Seek(&file, 0, SeekFrom::Current),
        dos.Seek(&file, -11, SeekFrom::Current),
        dos.Seek(&file, 0, SeekFrom::Current),
        dos.Seek(&file, 1000, SeekFrom::Current),
        dos.Seek(&file, 0, SeekFrom::Current),
        dos.Seek(&file, -3, SeekFrom::Current),
        dos.Seek(&file, 0, SeekFrom::Current),
    ];
    println!("ndk: dos seeks {:?}", seeks.iter().map(|seek| seek.as_ref().map_err(|error| error.code).copied()).collect::<Vec<_>>());
    ensure!(seeks[..2] == [Ok(0), Ok(4)] && [2, 4, 6, 8, 10].iter().all(|&refused| seeks[refused].is_err()));
    ensure!(seeks[10] == Err(code(t::ERROR_SEEK_ERROR)) && seeks[12..] == [Ok(10), Ok(7)]);
    ensure!(!dos.WaitForChar(&file, 0));
    dos.Close(file).map_err(failed)?;
    // The same on the boot volume, where this program's file is.
    {
        let mut program = [0u8; 128];
        let file = dos.Open(dos.GetProgramName(&mut program).map_err(failed)?, OpenMode::Old).map_err(failed)?;
        ensure!(dos.Seek(&file, 0, SeekFrom::End) == Ok(0));
        let size = dos.Seek(&file, 8, SeekFrom::Beginning).map_err(failed)?;
        ensure!(size > 1000 && dos.Seek(&file, 0, SeekFrom::Current) == Ok(8));
        ensure!(dos.Seek(&file, size + 1, SeekFrom::Beginning).is_err() && dos.Seek(&file, 1, SeekFrom::End).is_err());
        ensure!(dos.Seek(&file, -9, SeekFrom::Current).is_err() && dos.Seek(&file, size, SeekFrom::Beginning) == Ok(8));
    }

    // A NIL: handle has no handler behind it: every vector must fail or do nothing.
    println!("ndk: dos NIL:");
    let nil = dos.Open(c"NIL:", OpenMode::New).map_err(failed)?;
    ensure!(dos.ExamineFH(&nil).err() == Some(code(t::ERROR_ACTION_NOT_KNOWN)) && dos.NameFromFH(&nil, &mut name).is_err());
    ensure!(dos.DupLockFromFH(&nil).is_err() && dos.ParentOfFH(&nil).is_err());
    ensure!(dos.SetFileSize(&nil, 10, SeekFrom::Beginning).is_err());
    ensure!(dos.Seek(&nil, 0, SeekFrom::Beginning) == Err(code(t::ERROR_ACTION_NOT_KNOWN)));
    ensure!(!dos.SetMode(&nil, ConsoleMode::Raw) && !dos.SetMode(&nil, ConsoleMode::Cooked));
    ensure!(!dos.WaitForChar(&nil, 0) && !dos.WaitForChar(&nil, 1000) && !dos.IsInteractive(&nil));
    ensure!(dos.FGetC(&nil).is_none() && dos.FGets(&nil, &mut line) == Ok(None) && dos.FRead(&nil, &mut blocks, 1) == 0);
    let _ = dos.UnGetC(&nil, Some(b'x'));
    dos.Flush(&nil).map_err(failed)?;
    dos.FPutC(&nil, b'x').map_err(failed)?;
    dos.FPuts(&nil, c"nothing\n").map_err(failed)?;
    ensure!(dos.FWrite(&nil, b"abcd", 2) == 2);
    dos.Flush(&nil).map_err(failed)?;
    dos.Close(nil).map_err(failed)?;

    println!("ndk: dos examine");
    let date = t::DateStamp { ds_Days: 366, ds_Minute: 61, ds_Tick: 100 };
    ensure!(dos.SetFileDate(c"RAM:ndkdos/b", &date) == Ok(()));
    ensure!(dos.SetComment(c"RAM:ndkdos/b", c"a comment") == Ok(()));
    ensure!(dos.SetComment(c"RAM:ndkdos/none", c"x") == Err(code(t::ERROR_OBJECT_NOT_FOUND)));
    ensure!(dos.SetProtection(c"RAM:ndkdos/b", t::FIBF_ARCHIVE as i32) == Ok(()));
    let mut info = dos.Examine(&directory).map_err(failed)?;
    ensure!(info.fib_DirEntryType > 0 && info.as_raw().as_ptr() as usize % 4 == 0);
    let other = dos.Lock(c"RAM:", Access::Read).map_err(failed)?;
    ensure!(dos.ExNext(&other, &mut info) == Err(code(t::ERROR_OBJECT_WRONG_TYPE)));
    ensure!(dos.ExNext(&directory, &mut info) == Ok(true));
    ensure!(CStr::from_bytes_until_nul(&info.fib_FileName) == Ok(c"b"));
    ensure!(CStr::from_bytes_until_nul(&info.fib_Comment) == Ok(c"a comment"));
    ensure!(info.fib_Size == 10 && info.fib_DirEntryType < 0 && info.fib_Protection == t::FIBF_ARCHIVE as i32);
    ensure!((info.fib_Date.ds_Days, info.fib_Date.ds_Minute, info.fib_Date.ds_Tick) == (366, 61, 100));
    ensure!(dos.ExNext(&directory, &mut info) == Ok(false));
    ensure!(dos.ExNext(&directory, &mut info) == Err(code(t::ERROR_OBJECT_WRONG_TYPE)));
    drop((info, other));

    println!("ndk: dos current directory");
    ensure!(dos.Lock(c"b", Access::Read).is_err());
    let inside = dos.CurrentDir(&directory, || {
        let relative = dos.Lock(c"b", Access::Read).is_ok();
        let nested = dos.CurrentDir(&directory, || dos.Lock(c"b", Access::Read).is_ok());
        relative && nested == Ok(true) && dos.Lock(c"b", Access::Read).is_ok()
    });
    ensure!(inside == Ok(true));
    ensure!(dos.Lock(c"b", Access::Read).is_err());

    println!("ndk: dos objects");
    for kind in [DosObjectType::FileHandle, DosObjectType::ExAllControl, DosObjectType::Fib, DosObjectType::StdPkt, DosObjectType::RdArgs] {
        let object = dos.AllocDosObject(kind).ok_or("AllocDosObject failed")?;
        ensure!(object.kind() == kind);
        dos.FreeDosObject(object);
    }
    // Guards free what they hold: 4000 leaked FileInfoBlocks would be a megabyte.
    let before = free();
    for _ in 0..4000 {
        let info = dos.Examine(&directory).map_err(failed)?;
        ensure!(info.fib_DirEntryType > 0);
        let _ = dos.AllocDosObject(DosObjectType::StdPkt).ok_or("AllocDosObject failed")?;
        let _ = dos.DupLock(&directory).map_err(failed)?;
    }
    ensure!(free() + 200_000 > before);

    println!("ndk: dos loading");
    // SAFETY: a text file is not a load module.
    ensure!(unsafe { dos.LoadSeg(c"RAM:ndkdos/b") }.err().is_some());
    // SAFETY: there is no such file.
    ensure!(unsafe { dos.LoadSeg(c"RAM:ndkdos/none") }.err() == Some(code(t::ERROR_OBJECT_NOT_FOUND)));
    let mut program = [0u8; 128];
    let program = dos.GetProgramName(&mut program).map_err(failed)?;
    // SAFETY: this program's own file is a load module the linker wrote.
    let loaded = unsafe { dos.LoadSeg(program) }.map_err(failed)?;
    ensure!(!loaded.as_raw().is_null());
    dos.UnLoadSeg(loaded);
    let before = free();
    for _ in 0..4 {
        // SAFETY: as above. Dropping unloads.
        unsafe { dos.LoadSeg(program) }.map_err(failed)?;
    }
    ensure!(free() + 200_000 > before);

    println!("ndk: dos shell");
    ensure!(dos.SetProgramName(program));
    let mut text = [0u8; 128];
    let prompt = dos.GetPrompt(&mut text).map_err(failed)?;
    ensure!(dos.SetPrompt(prompt));
    let mut text = [0u8; 128];
    let current = dos.GetCurrentDirName(&mut text).map_err(failed)?;
    ensure!(dos.SetCurrentDirName(current));
    ensure!(dos.GetProgramName(&mut []).err() == Some(code(t::ERROR_LINE_TOO_LONG)));

    println!("ndk: dos dates");
    let now = dos.DateStamp();
    ensure!(now.ds_Days >= 0 && (0..1440).contains(&now.ds_Minute) && (0..3000).contains(&now.ds_Tick));
    let first = t::DateStamp { ds_Days: 0, ds_Minute: 61, ds_Tick: 150 };
    let (mut day, mut date, mut time) = ([0xaau8; 16], [0xaau8; 16], [0xaau8; 16]);
    ensure!(dos.DateToStr(&first, DateFormat::Dos, false, Some(&mut day), Some(&mut date), Some(&mut time)));
    ensure!(CStr::from_bytes_until_nul(&day) == Ok(c"Sunday"));
    ensure!(CStr::from_bytes_until_nul(&date) == Ok(c"01-Jan-78"));
    ensure!(CStr::from_bytes_until_nul(&time) == Ok(c"01:01:03"));
    ensure!(dos.DateToStr(&first, DateFormat::Int, false, None, Some(&mut date), None));
    // The Autodoc says yy-mmm-dd; Kickstart 2.04, 3.0 and 3.2 write the month as a number,
    // and a system with locale.library loaded may write it either way.
    let international = CStr::from_bytes_until_nul(&date).map_err(|_| "DateToStr left no NUL")?;
    if international != c"78-01-01" {
        println!("ndk: dos international date is {international:?}");
    }
    ensure!(international.to_bytes().starts_with(b"78-") && international.to_bytes().ends_with(b"-01"));
    ensure!(dos.DateToStr(&first, DateFormat::Usa, true, None, None, None));
    // A stamp out of range is refused and nothing is written.
    let last = t::DateStamp { ds_Days: 0, ds_Minute: 1439, ds_Tick: 2999 };
    ensure!(dos.DateToStr(&last, DateFormat::Dos, false, None, None, Some(&mut time)));
    ensure!(CStr::from_bytes_until_nul(&time) == Ok(c"23:59:59"));
    (day, date, time) = ([0xaa; 16], [0xaa; 16], [0xaa; 16]);
    for (days, minute, tick) in [(-1, 0, 0), (0, -1, 0), (0, 1440, 0), (0, 0, -1), (0, 0, 3000), (i32::MIN, i32::MAX, i32::MAX)] {
        let stamp = t::DateStamp { ds_Days: days, ds_Minute: minute, ds_Tick: tick };
        ensure!(!dos.DateToStr(&stamp, DateFormat::Dos, true, Some(&mut day), Some(&mut date), Some(&mut time)));
    }
    ensure!(day == [0xaa; 16] && date == [0xaa; 16] && time == [0xaa; 16]);
    let mut parsed = t::DateStamp { ds_Days: 9, ds_Minute: 9, ds_Tick: 9 };
    ensure!(dos.StrToDate(&mut parsed, DateFormat::Dos, false, Some(c"02-Jan-78"), None));
    ensure!((parsed.ds_Days, parsed.ds_Minute, parsed.ds_Tick) == (1, 9, 9));
    ensure!(dos.StrToDate(&mut parsed, DateFormat::Dos, false, None, Some(c"01:01:03")));
    ensure!((parsed.ds_Days, parsed.ds_Minute, parsed.ds_Tick) == (1, 61, 150));
    ensure!(dos.StrToDate(&mut parsed, DateFormat::Cdn, true, Some(c"03-01-78"), Some(c"00:00:00")));
    ensure!((parsed.ds_Days, parsed.ds_Minute, parsed.ds_Tick) == (2, 0, 0));
    ensure!(!dos.StrToDate(&mut parsed, DateFormat::Dos, false, Some(c"not a date"), None));
    ensure!(!dos.StrToDate(&mut parsed, DateFormat::Dos, false, Some(c"0000000000000001-Jan-78"), None));
    ensure!((parsed.ds_Days, parsed.ds_Minute, parsed.ds_Tick) == (2, 0, 0));

    println!("ndk: dos variables");
    let mut value = [0xaau8; 16];
    let _ = dos.DeleteVar(c"NdkDosCheck", t::GVF_LOCAL_ONLY);
    ensure!(dos.GetVar(c"NdkDosCheck", &mut value, t::GVF_LOCAL_ONLY) == Err(code(t::ERROR_OBJECT_NOT_FOUND)));
    ensure!(dos.SetVar(c"NdkDosCheck", b"hello", t::GVF_LOCAL_ONLY) == Ok(()));
    ensure!(dos.GetVar(c"NdkDosCheck", &mut value, t::GVF_LOCAL_ONLY) == Ok(5) && &value[..6] == b"hello\0");
    ensure!(dos.IoErr() == 5);
    ensure!(dos.GetVar(c"NdkDosCheck", &mut value[..3], t::GVF_LOCAL_ONLY) == Ok(2) && &value[..6] == b"he\0lo\0");
    ensure!(dos.GetVar(c"NdkDosCheck", &mut [], t::GVF_LOCAL_ONLY) == Err(code(t::ERROR_BAD_NUMBER)));
    ensure!(dos.SetVar(c"NdkDosCheck", b"", t::GVF_LOCAL_ONLY) == Ok(()));
    ensure!(dos.GetVar(c"NdkDosCheck", &mut value, t::GVF_LOCAL_ONLY) == Ok(0));
    ensure!(dos.SetVar(c"NdkDosCheck", b"x", 0x10_0000) == Err(code(t::ERROR_BAD_NUMBER)));
    ensure!(dos.GetVar(c"NdkDosCheck", &mut value, 2) == Err(code(t::ERROR_BAD_NUMBER)));
    ensure!(dos.SetVar(c"Ndk//Check", b"x", t::GVF_LOCAL_ONLY) == Err(code(t::ERROR_INVALID_COMPONENT_NAME)));
    ensure!(dos.DeleteVar(c"NdkDosCheck", t::GVF_LOCAL_ONLY) == Ok(()));
    ensure!(dos.DeleteVar(c"NdkDosCheck", t::GVF_LOCAL_ONLY).is_err());

    println!("ndk: dos errors and output");
    dos.SetIoErr(7);
    ensure!(dos.IoErr() == 7 && dos.SetIoErr(0) == 7);
    let mut message = [0u8; 80];
    let length = dos.Fault(t::ERROR_OBJECT_NOT_FOUND as i32, c"ndk", &mut message);
    ensure!(length > 5 && message[..5] == *b"ndk: " && message[length] == 0);
    // The Autodoc says Fault sets IoErr to the code; Kickstart 2.04, 3.0 and 3.2 do not.
    ensure!(dos.IoErr() == 0);
    ensure!(dos.Fault(0, c"ndk", &mut message) == 0);
    ensure!(dos.Fault(t::ERROR_OBJECT_NOT_FOUND as i32, c"ndk", &mut []) == 0);
    let mut short = [0xaau8; 8];
    ensure!(dos.Fault(t::ERROR_OBJECT_NOT_FOUND as i32, c"ndk", &mut short[..6]) <= 6 && short[6..] == [0xaa; 2]);
    ensure!(dos.PrintFault(t::ERROR_OBJECT_NOT_FOUND as i32, c"ndk: dos PrintFault"));
    ensure!(dos.IoErr() == t::ERROR_OBJECT_NOT_FOUND as i32);
    ensure!(dos.WriteChars(b"") == Ok(0));
    ensure!(dos.WriteChars(b"ndk: dos WriteChars\n") == Ok(20));
    ensure!(dos.PutStr(c"ndk: dos PutStr\n") == Ok(()));
    if let Some(output) = dos.Output() {
        dos.Flush(&output).map_err(failed)?;
    }

    println!("ndk: dos patterns and paths");
    let mut tokens = [0u8; 32];
    {
        let (pattern, wild) = dos.ParsePattern(c"#?.info", &mut tokens).ok_or("ParsePattern failed")?;
        ensure!(wild && dos.MatchPattern(&pattern, c"Disk.info") && !dos.MatchPattern(&pattern, c"Disk.INFO"));
        ensure!(!dos.MatchPattern(&pattern, c"Disk.inf"));
    }
    {
        let (pattern, wild) = dos.ParsePatternNoCase(c"#?.info", &mut tokens).ok_or("ParsePatternNoCase failed")?;
        ensure!(wild && dos.MatchPatternNoCase(&pattern, c"Disk.INFO") && !dos.MatchPatternNoCase(&pattern, c"Disk"));
    }
    ensure!(matches!(dos.ParsePattern(c"plain", &mut tokens), Some((_, false))));
    ensure!(dos.ParsePattern(c"#?.info", &mut tokens[..2]).is_none());
    ensure!(dos.ParsePattern(c"#?", &mut []).is_none() && dos.ParsePatternNoCase(c"#?", &mut []).is_none());
    // The deepest nesting is refused, not run off the stack.
    let deep = std::ffi::CString::new("(".repeat(400) + "a" + &")".repeat(400)).map_err(|error| error.to_string())?;
    let mut tokens = [0u8; 2048];
    if let Some((pattern, _)) = dos.ParsePattern(&deep, &mut tokens) {
        let _ = dos.MatchPattern(&pattern, c"a");
    }

    ensure!(dos.FilePart(c"xxx:yyy/zzz/qqq") == c"qqq" && dos.FilePart(c"xxx:yyy") == c"yyy");
    ensure!(dos.FilePart(c"qqq") == c"qqq" && dos.FilePart(c"") == c"");
    ensure!(dos.PathPart(c"xxx:yyy/zzz/qqq") == b"xxx:yyy/zzz" && dos.PathPart(c"xxx:yyy") == b"xxx:");
    ensure!(dos.PathPart(c"qqq") == b"" && dos.PathPart(c"") == b"");
    let mut path = [0xaau8; 16];
    path[..8].copy_from_slice(b"RAM:dir\0");
    ensure!(dos.AddPart(&mut path[..13], c"file") && &path[..13] == b"RAM:dir/file\0");
    ensure!(!dos.AddPart(&mut path[..13], c"x") && &path[..13] == b"RAM:dir/file\0");
    ensure!(path[13..] == [0xaa; 3]);
    ensure!(dos.AddPart(&mut path[..13], c"DF0:x") && &path[..6] == b"DF0:x\0");
    ensure!(!dos.AddPart(&mut [b'a', b'b'], c"x") && !dos.AddPart(&mut [], c"x"));

    println!("ndk: dos arguments");
    // The template comes first, as in the Autodoc's synopsis and not as the SFD names the arguments.
    ensure!(dos.FindArg(c"FROM/A,TO/K,ALL/S", c"TO") == Some(1));
    ensure!(dos.FindArg(c"FROM/A,TO/K,ALL/S", c"ALL") == Some(2));
    ensure!(dos.FindArg(c"FROM/A,Q=QUICK/S", c"Q") == Some(1));
    ensure!(dos.FindArg(c"FROM/A,TO/K,ALL/S", c"NONE").is_none());
    ensure!(dos.FindArg(c"TO", c"FROM/A,TO/K,ALL/S").is_none());
    ensure!(dos.StrToLong(c"  42x") == Some((4, 42)) && dos.StrToLong(c"7") == Some((1, 7)));
    ensure!(dos.StrToLong(c" \t x").is_none() && dos.StrToLong(c"").is_none() && dos.StrToLong(c"x").is_none());

    let mut array = [0i32; 3];
    ensure!(dos.ReadArgs(c"NAME/A,ALL/S,COUNT/N,MORE", &mut array).err() == Some(code(t::ERROR_BAD_TEMPLATE)));
    ensure!(dos.ReadArgs(c"NAME/A,ALL/X", &mut array).err() == Some(code(t::ERROR_BAD_TEMPLATE)));
    ensure!(dos.ReadArgs(c"NAME/", &mut array).err() == Some(code(t::ERROR_BAD_TEMPLATE)));
    // Only one /M: the second would take what the first collects.
    ensure!(dos.ReadArgs(c"A/M,B/M", &mut array).err() == Some(code(t::ERROR_BAD_TEMPLATE)));
    ensure!(dos.ReadArgs(c"A/M,B/S,C/K/m", &mut array).err() == Some(code(t::ERROR_BAD_TEMPLATE)));
    let read_args = |line: &[u8], array: &mut [i32; 3]| -> Result<Result<(String, bool, i32), Error>, String> {
        let file = dos.Open(c"RAM:ndkdos/args", OpenMode::New).map_err(failed)?;
        ensure!(dos.Write(&file, line) == Ok(line.len()));
        dos.Close(file).map_err(failed)?;
        let file = dos.Open(c"RAM:ndkdos/args", OpenMode::Old).map_err(failed)?;
        // SAFETY: the file stays open until the process's own input is selected again below.
        let input = unsafe { amiga_sys::dos::SelectInput(dos.as_raw(), file.as_raw()) };
        let parsed = dos.ReadArgs(c"NAME/A,ALL/S,COUNT/N", array).map(|args| {
            // SAFETY: NAME is required and COUNT was given or left zero; both live as long as `args`.
            let result = unsafe {
                let count = (array[2] as *const i32).as_ref().copied().unwrap_or(-1);
                (CStr::from_ptr(array[0] as *const _).to_string_lossy().into_owned(), array[1] != 0, count)
            };
            dos.FreeArgs(args);
            result
        });
        // SAFETY: this is the input stream the process had.
        unsafe { amiga_sys::dos::SelectInput(dos.as_raw(), input) };
        Ok(parsed)
    };
    ensure!(read_args(b"\"some name\" count=42 all\n", &mut array)? == Ok(("some name".into(), true, 42)));
    array = [0; 3];
    ensure!(read_args(b"other\n", &mut array)? == Ok(("other".into(), false, -1)));
    array = [0; 3];
    ensure!(read_args(b"all\n", &mut array)? == Err(code(t::ERROR_REQUIRED_ARG_MISSING)));
    let before = free();
    for _ in 0..200 {
        array = [0; 3];
        ensure!(read_args(b"name count 7\n", &mut array)?.is_ok());
    }
    ensure!(free() + 100_000 > before);

    // Every lock and file is released: the directory can go.
    drop(directory);
    ensure!(dos.DeleteFile(c"RAM:ndkdos") == Err(code(t::ERROR_DIRECTORY_NOT_EMPTY)));
    ensure!(dos.DeleteFile(c"RAM:ndkdos/args") == Ok(()) && dos.DeleteFile(c"RAM:ndkdos/b") == Ok(()));
    ensure!(dos.DeleteFile(c"RAM:ndkdos") == Ok(()));
    Ok(())
}
