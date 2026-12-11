//! dos.library: the reviewed methods beyond the core in `ndk_handles`, and
//! the vectors the review table marks safe. Works in `RAM:` only.

use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosEntryType, DosObjectType, Error, ExAllControl, ExAllType, NotifyBy, OpenMode, SeekFrom};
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
    let root = dos.ParentDir(&directory).map_err(|_| "ParentDir failed")?.ok_or("ParentDir of a directory in the root")?;
    ensure!(dos.SameLock(&root, &directory) == Ok(t::LOCK_SAME_VOLUME as i32));
    ensure!(matches!(dos.ParentDir(&root), Ok(None)));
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

    dos_list(&dos)?;
    notify(&dos, &exec)?;
    exall(&dos)?;
    forgotten(&dos, &exec)?;
    matching(&dos, &exec)?;

    // Every lock and file is released: the directory can go.
    drop(directory);
    ensure!(dos.DeleteFile(c"RAM:ndkdos") == Err(code(t::ERROR_DIRECTORY_NOT_EMPTY)));
    ensure!(dos.DeleteFile(c"RAM:ndkdos/args") == Ok(()) && dos.DeleteFile(c"RAM:ndkdos/b") == Ok(()));
    ensure!(dos.DeleteFile(c"RAM:ndkdos") == Ok(()));
    Ok(())
}

/// A name from the system, for printing.
fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Writes a file of `size` bytes.
fn make(dos: &Dos, name: &CStr, size: usize) -> crate::Check {
    let file = dos.Open(name, OpenMode::New).map_err(|error| error.to_string())?;
    ensure!(dos.Write(&file, &vec![b'x'; size]) == Ok(size));
    dos.Close(file).map_err(|error| error.to_string())
}

/// What one entry of the DOS list says, copied while the list is locked.
#[derive(Debug, PartialEq)]
struct Row {
    kind: Option<DosEntryType>,
    name: Vec<u8>,
    task: bool,
    date: Option<(i32, i32, i32)>,
    disk: Option<i32>,
    locks: usize,
    first: t::BPTR,
    target: Option<Vec<u8>>,
    address: usize,
}

/// The entries of the DOS list with this name, or all of them for `None`.
/// Nothing here waits for a handler: the rows are printed by the caller.
fn rows(dos: &Dos, name: Option<&CStr>) -> Vec<Row> {
    const ALL: u32 = t::LDF_DEVICES | t::LDF_VOLUMES | t::LDF_ASSIGNS;
    let mut rows = Vec::new();
    let Some(list) = dos.LockDosList(ALL | t::LDF_READ) else { return rows };
    let mut entry = None;
    while let Some(next) = name.map_or_else(|| dos.NextDosEntry(&list, entry, ALL), |name| dos.FindDosEntry(&list, entry, name, ALL)) {
        let (mut text, mut locks) = ([0u8; 256], [t::BPTR::NULL; 4]);
        rows.push(Row {
            kind: next.entry_type(),
            name: next.name(&mut text).to_vec(),
            task: next.task().is_some(),
            date: next.volume_date().map(|date| (date.ds_Days, date.ds_Minute, date.ds_Tick)),
            disk: next.disk_type(),
            locks: next.locks(&mut locks),
            first: locks[0],
            target: next.assign_name(&mut text).map(<[u8]>::to_vec),
            address: next.as_raw().as_ptr() as usize,
        });
        entry = Some(next);
    }
    dos.UnLockDosList(list);
    rows
}

fn dos_list(dos: &Dos) -> crate::Check {
    const ALL: u32 = t::LDF_DEVICES | t::LDF_VOLUMES | t::LDF_ASSIGNS;
    let failed = |error: Error| error.to_string();
    println!("ndk: dos list");
    for name in [c"ndkassign", c"ndklate", c"ndkpath"] {
        let _ = dos.AssignLock(name, None);
    }
    // Flags that are not one access and some kinds lock nothing.
    for flags in [0, t::LDF_READ, t::LDF_VOLUMES, t::LDF_VOLUMES | t::LDF_READ | t::LDF_WRITE, t::LDF_VOLUMES | t::LDF_READ | t::LDF_ENTRY, t::LDF_VOLUMES | t::LDF_READ | t::LDF_DELETE, !0] {
        ensure!(dos.LockDosList(flags).is_none() && dos.AttemptLockDosList(flags).is_none());
    }

    let all = rows(dos, None);
    for row in &all {
        println!("     {:?} {} task {} date {:?} type {:x?} locks {} target {:?}", row.kind, show(&row.name), row.task, row.date.map(|date| date.0), row.disk, row.locks, row.target.as_deref().map(show));
    }
    ensure!(all.iter().all(|row| row.kind.is_some() && !row.name.is_empty()));
    // RAM: has been used: its device and its volume are there, with a handler.
    ensure!(all.iter().any(|row| row.kind == Some(DosEntryType::Device) && row.name.eq_ignore_ascii_case(b"RAM") && row.task));
    ensure!(all.iter().any(|row| row.kind == Some(DosEntryType::Volume) && row.task));
    // What belongs to another type of entry is not offered.
    ensure!(all.iter().all(|row| (row.kind == Some(DosEntryType::Volume)) == row.date.is_some() && row.date.is_some() == row.disk.is_some()));
    ensure!(all.iter().all(|row| (row.kind == Some(DosEntryType::Directory)) == (row.locks > 0)));
    ensure!(all.iter().all(|row| matches!(row.kind, Some(DosEntryType::Late | DosEntryType::NonBinding)) == row.target.is_some()));
    ensure!(rows(dos, Some(c"RAM")).iter().any(|row| row.kind == Some(DosEntryType::Device)));
    ensure!(rows(dos, Some(c"ram")).len() == rows(dos, Some(c"RAM")).len());
    ensure!(rows(dos, Some(c"RAM:")).is_empty() && rows(dos, Some(c"ndknosuch")).is_empty());

    {
        let list = dos.LockDosList(t::LDF_VOLUMES | t::LDF_READ).ok_or("LockDosList")?;
        ensure!(list.flags() == t::LDF_VOLUMES | t::LDF_READ);
        let volumes = list.entries(t::LDF_VOLUMES).count();
        ensure!(volumes == all.iter().filter(|row| row.kind == Some(DosEntryType::Volume)).count());
        ensure!(list.entries(t::LDF_VOLUMES | t::LDF_READ).count() == volumes);
        // A finished iterator stays finished.
        let mut entries = list.entries(t::LDF_VOLUMES);
        ensure!(entries.by_ref().count() == volumes && entries.next().is_none());
        // Kinds that are not locked, and flags that are not kinds, give nothing.
        ensure!(list.entries(t::LDF_DEVICES).count() == 0 && list.entries(ALL).count() == 0 && list.entries(0).count() == 0);
        ensure!(dos.NextDosEntry(&list, None, t::LDF_ASSIGNS).is_none() && dos.NextDosEntry(&list, None, t::LDF_VOLUMES | t::LDF_ENTRY).is_none());
        ensure!(dos.FindDosEntry(&list, None, c"RAM", t::LDF_DEVICES).is_none());
        let first = dos.NextDosEntry(&list, None, t::LDF_VOLUMES).ok_or("no volume")?;
        // The vector from an entry of the name it looks for (OS_DEFECTS.md):
        // the LockDosList Autodoc's loop ends only if it goes past that entry.
        let mut name = first.name(&mut [0u8; 256]).to_vec();
        name.push(0);
        let name = CStr::from_bytes_with_nul(&name).map_err(|_| "volume name with a NUL")?;
        // SAFETY: the list is locked for volumes, `first` came from it, and the name is NUL-terminated.
        let raw = unsafe { amiga_sys::dos::FindDosEntry(dos.as_raw(), first.as_raw().as_ptr(), name.as_ptr().cast(), t::LDF_VOLUMES) };
        println!("     raw FindDosEntry from volume {} with its own name: {}", show(name.to_bytes()), if raw == first.as_raw().as_ptr() { "returns that volume" } else { "goes past it" });
        ensure!(dos.FindDosEntry(&list, Some(first), name, t::LDF_VOLUMES).is_none_or(|next| next.as_raw() != first.as_raw()));
        // A name is cut to the buffer.
        let mut two = [0u8; 2];
        ensure!(first.name(&mut two).len() == 2 && first.name(&mut []).is_empty());
        ensure!(first.assign_name(&mut two).is_none() && first.locks(&mut []) == 0);
        // The lock nests, and an assign cannot be changed under it.
        let again = dos.LockDosList(ALL | t::LDF_READ).ok_or("nested LockDosList")?;
        let third = dos.AttemptLockDosList(t::LDF_ASSIGNS | t::LDF_READ);
        ensure!(dos.NextDosEntry(&again, Some(first), t::LDF_VOLUMES).map(|next| next.as_raw()) == dos.NextDosEntry(&list, Some(first), t::LDF_VOLUMES).map(|next| next.as_raw()));
        ensure!(dos.AssignLate(c"ndklate", c"RAM:") == Err(code(t::ERROR_OBJECT_IN_USE)));
        ensure!(dos.AssignPath(c"ndkpath", c"RAM:") == Err(code(t::ERROR_OBJECT_IN_USE)));
        ensure!(matches!(dos.AssignLock(c"ndkassign", None), Err((error, None)) if error == code(t::ERROR_OBJECT_IN_USE)));
        let attempted = third.is_some();
        drop(third);
        // SAFETY: the guard takes `head` over again at once.
        let head = unsafe { again.into_raw() };
        // SAFETY: `head` is what this task's LockDosList returned for these flags, not yet undone.
        dos.UnLockDosList(unsafe { amiga_sys::dos::DosListLock::from_raw(dos, ALL | t::LDF_READ, head) }.ok_or("no memory")?);
        drop(list);
        println!("     AttemptLockDosList for reading under a read lock: {attempted}");
    }
    // A write lock, as a program that adds or removes entries takes it.
    let write = dos.AttemptLockDosList(ALL | t::LDF_WRITE);
    let writable = write.as_ref().is_some_and(|list| list.entries(ALL).count() == all.len());
    drop(write);
    println!("     AttemptLockDosList for writing: {writable}");
    ensure!(rows(dos, None) == all);

    println!("ndk: dos assigns");
    let lock = || dos.Lock(c"RAM:ndkdos", Access::Read).map_err(failed);
    for bad in [c"", c"ndk:assign", c"ndkassign:"] {
        ensure!(matches!(dos.AssignLock(bad, Some(lock()?)), Err((error, Some(_))) if error == code(t::ERROR_INVALID_COMPONENT_NAME)));
        ensure!(dos.AssignLate(bad, c"RAM:") == Err(code(t::ERROR_INVALID_COMPONENT_NAME)) && dos.AssignPath(bad, c"RAM:") == Err(code(t::ERROR_INVALID_COMPONENT_NAME)));
        ensure!(matches!(dos.AssignAdd(bad, lock()?), Err((error, _)) if error == code(t::ERROR_INVALID_COMPONENT_NAME)));
        ensure!(dos.RemAssignList(bad, &lock()?) == Err(code(t::ERROR_INVALID_COMPONENT_NAME)));
    }
    let long = std::ffi::CString::new(vec![b'n'; 30]).map_err(|error| error.to_string())?;
    let longer = std::ffi::CString::new(vec![b'n'; 31]).map_err(|error| error.to_string())?;
    ensure!(dos.AssignLate(&longer, c"RAM:") == Err(code(t::ERROR_INVALID_COMPONENT_NAME)));
    // A device's name is taken.
    ensure!(matches!(dos.AssignLock(c"RAM", Some(lock()?)), Err((_, Some(_)))));

    let before = free();
    for round in 0..40 {
        let wanted = lock()?;
        let raw = wanted.as_raw();
        ensure!(dos.AssignLock(c"ndkassign", Some(wanted)).is_ok());
        let found = rows(dos, Some(c"NDKASSIGN"));
        ensure!(found.len() == 1 && found[0].kind == Some(DosEntryType::Directory) && found[0].name == b"ndkassign" && found[0].locks == 1 && found[0].first == raw && found[0].target.is_none());
        let through = dos.Lock(c"ndkassign:b", Access::Read).map_err(failed)?;
        ensure!(dos.NameFromLock(&through, &mut [0u8; 64]).map_err(failed)?.to_bytes().ends_with(b":ndkdos/b"));
        drop(through);
        // A second directory; a lock that is not taken comes back.
        ensure!(dos.AssignAdd(c"ndkassign", dos.Lock(c"RAM:", Access::Read).map_err(failed)?).is_ok());
        ensure!(rows(dos, Some(c"ndkassign"))[0].locks == 2);
        let Err((_, back)) = dos.AssignAdd(c"ndknosuch", lock()?) else { return Err("AssignAdd to no assign".into()) };
        ensure!(dos.SameLock(&back, &lock()?) == Ok(t::LOCK_SAME as i32));
        ensure!(dos.RemAssignList(c"ndkassign", &dos.Lock(c"RAM:", Access::Read).map_err(failed)?) == Ok(()));
        ensure!(rows(dos, Some(c"ndkassign"))[0].locks == 1);
        let first = dos.RemAssignList(c"ndkassign", &back);
        let left = rows(dos, Some(c"ndkassign")).first().map(|row| row.locks);

        ensure!(dos.AssignLate(c"ndklate", c"RAM:ndkdos") == Ok(()));
        let late = rows(dos, Some(c"ndklate"));
        ensure!(late.len() == 1 && late[0].kind == Some(DosEntryType::Late) && late[0].target.as_deref() == Some(&b"RAM:ndkdos"[..]) && late[0].locks == 0);
        // Its first use makes it an assign to a lock.
        drop(dos.Lock(c"ndklate:b", Access::Read).map_err(failed)?);
        let bound = rows(dos, Some(c"ndklate"));
        ensure!(bound.len() == 1 && bound[0].kind == Some(DosEntryType::Directory) && bound[0].locks == 1 && bound[0].target.is_none());

        ensure!(dos.AssignPath(c"ndkpath", c"RAM:ndkdos") == Ok(()));
        drop(dos.Lock(c"ndkpath:b", Access::Read).map_err(failed)?);
        let path = rows(dos, Some(c"ndkpath"));
        ensure!(path.len() == 1 && path[0].kind == Some(DosEntryType::NonBinding) && path[0].target.as_deref() == Some(&b"RAM:ndkdos"[..]));
        let replaced = (dos.AssignLate(c"ndkpath", c"RAM:"), dos.AssignPath(c"ndklate", c"RAM:"), rows(dos, Some(c"ndkpath")).len(), rows(dos, Some(c"ndklate")).len());

        // The longest name: Kickstart 3.2 takes no more, and loses 16 bytes each time it is asked to.
        ensure!(dos.AssignLate(&long, c"RAM:") == Ok(()));
        ensure!(rows(dos, Some(&long)).first().map(|row| &row.name[..]) == Some(long.to_bytes()));
        for name in [c"ndkassign", c"ndklate", c"ndkpath", &*long] {
            ensure!(dos.AssignLock(name, None).is_ok() || (name == c"ndkassign" && left.is_none()));
            ensure!(rows(dos, Some(name)).is_empty());
        }
        let absent = dos.AssignLock(c"ndkassign", None).map_err(|(error, _)| error);
        if round == 0 {
            println!("     RemAssignList of the only directory: {first:?}, directories left {left:?}; late entry at the same address once bound: {}", late[0].address == bound[0].address);
            println!("     AssignLate over AssignPath, AssignPath over AssignLate, entries of each name: {replaced:?}; cancelling no assign: {absent:?}");
        }
    }
    println!("     {} bytes fewer free after 40 rounds", before.wrapping_sub(free()) as i32);
    ensure!(free() + 2000 > before);
    Ok(())
}

/// Waits up to two seconds for `ready`.
fn arrives(dos: &Dos, mut ready: impl FnMut() -> bool) -> bool {
    (0..100).any(|_| {
        dos.Delay(1);
        ready()
    })
}

fn notify(dos: &Dos, exec: &Exec) -> crate::Check {
    println!("ndk: dos notification");
    let _ = dos.DeleteFile(c"RAM:ndkdos/watched");
    for (by, flags) in [(NotifyBy::Message, t::NRF_SEND_MESSAGE), (NotifyBy::Signal, t::NRF_WAIT_REPLY), (NotifyBy::Signal, t::NRF_MAGIC), (NotifyBy::Message, t::NRF_SEND_SIGNAL), (NotifyBy::Message, 4), (NotifyBy::Message, 0x10000)] {
        ensure!(dos.StartNotify(c"RAM:ndkdos/watched", by, flags, 0).err() == Some(code(t::ERROR_BAD_NUMBER)));
    }
    // What the handlers of this system say; only RAM: is known to accept.
    amiga_sys::dos::without_requesters(|| -> crate::Check {
        let refusals = |print: bool| -> crate::Check {
            for name in [c"SYS:", c"DF0:", c"CON:", c"RAW:", c"NIL:", c"NIL:x", c"ndknosuch:x", c"n234567890123456789012345678901:x"] {
                let by_signal = dos.StartNotify(name, NotifyBy::Signal, 0, 0).map(|_| ());
                let by_message = dos.StartNotify(name, NotifyBy::Message, t::NRF_NOTIFY_INITIAL, 0).map(|_| ());
                if print {
                    println!("     StartNotify {name:?}: {by_signal:?}, {by_message:?}");
                }
                ensure!(by_signal == by_message && by_signal != Err(code(0)));
                // No request is made of a handler that is not a filing system, or of none.
                ensure!(matches!(name.to_bytes()[0], b'S' | b'D') || by_signal == Err(code(t::ERROR_ACTION_NOT_KNOWN)));
            }
            Ok(())
        };
        refusals(true)?;
        let before = free();
        for _ in 0..20 {
            refusals(false)?;
        }
        println!("     {} bytes fewer free after 20 rounds of refusals", before.wrapping_sub(free()) as i32);
        ensure!(free() + 1000 > before);
        Ok(())
    })?;
    // A path with no device, and one that starts at the root of the current volume.
    ensure!(dos.CurrentDir(&dos.Lock(c"RAM:ndkdos", Access::Read).map_err(|error| error.to_string())?, || dos.StartNotify(c"watched", NotifyBy::Signal, 0, 0).is_ok() && dos.StartNotify(c":ndkdos/watched", NotifyBy::Message, 0, 0).is_ok() && dos.StartNotify(c"", NotifyBy::Signal, 0, 0).is_ok()) == Ok(true));

    // The first round makes the file, which stays in RAM:.
    let mut before = 0;
    for round in 0..31 {
        if round == 1 {
            before = free();
        }
        // A signal when a file changes: after it is closed.
        let signal = dos.StartNotify(c"RAM:ndkdos/watched", NotifyBy::Signal, 0, 7).map_err(|error| error.to_string())?;
        let mask = signal.signal_mask();
        // SAFETY: the request is alive and only read.
        ensure!(mask.count_ones() == 1 && mask & 0xffff == 0 && unsafe { signal.as_raw().as_ref() }.nr_UserData == 7);
        ensure!(exec.SetSignal(0, mask) & mask == 0 && !signal.take_message());
        make(dos, c"RAM:ndkdos/watched", 3)?;
        ensure!(arrives(dos, || exec.SetSignal(0, mask) & mask != 0));
        // Told once at the start when asked to be.
        let initial = dos.StartNotify(c"RAM:ndkdos/watched", NotifyBy::Signal, t::NRF_NOTIFY_INITIAL, 0).map_err(|error| error.to_string())?;
        ensure!(initial.signal_mask() != mask);
        ensure!(arrives(dos, || exec.SetSignal(0, initial.signal_mask()) & initial.signal_mask() != 0));
        dos.EndNotify(initial);

        // Messages for a directory: a file made in it.
        let messages = dos.StartNotify(c"RAM:ndkdos", NotifyBy::Message, t::NRF_WAIT_REPLY, 9).map_err(|error| error.to_string())?;
        let port = messages.signal_mask();
        ensure!(port.count_ones() == 1 && port != mask && !messages.take_message());
        make(dos, c"RAM:ndkdos/made", 1)?;
        ensure!(arrives(dos, || messages.take_message()));
        let mut more = 0;
        while messages.take_message() {
            more += 1;
        }
        ensure!(dos.DeleteFile(c"RAM:ndkdos/made") == Ok(()));
        // The request ends with a message at its port that was never taken.
        let waiting = arrives(dos, || exec.SetSignal(0, 0) & port != 0);
        ensure!(waiting);
        drop(messages);
        let initial = dos.StartNotify(c"RAM:ndkdos", NotifyBy::Message, t::NRF_NOTIFY_INITIAL, 0).map_err(|error| error.to_string())?;
        ensure!(arrives(dos, || initial.take_message()));
        drop(initial);

        // The signal is told of the next change too, and of none after the end.
        make(dos, c"RAM:ndkdos/watched", 4)?;
        ensure!(arrives(dos, || exec.SetSignal(0, mask) & mask != 0));
        dos.EndNotify(signal);
        ensure!(dos.DeleteFile(c"RAM:ndkdos/watched") == Ok(()));
        if round == 0 {
            println!("     further messages for one new file: {more}");
        }
    }
    println!("     {} bytes fewer free after 30 rounds", before.wrapping_sub(free()) as i32);
    ensure!(free() + 400 > before);
    Ok(())
}

/// The names and sizes of a directory by `Examine` and `ExNext`, sorted.
fn listing(dos: &Dos, directory: &CStr) -> Result<Vec<(Vec<u8>, i32, i32)>, String> {
    let lock = dos.Lock(directory, Access::Read).map_err(|error| error.to_string())?;
    let mut info = dos.Examine(&lock).map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    while dos.ExNext(&lock, &mut info).map_err(|error| error.to_string())? {
        let name: Vec<u8> = info.fib_FileName.iter().map(|&byte| byte as u8).take_while(|&byte| byte != 0).collect();
        entries.push((name, info.fib_DirEntryType, info.fib_Size));
    }
    entries.sort();
    Ok(entries)
}

/// A whole directory by `ExAll`: names, types and sizes, sorted, and how
/// many calls it took.
fn scan(dos: &Dos, directory: &CStr, size: usize, data: ExAllType, pattern: Option<&CStr>) -> Result<(Vec<(Vec<u8>, i32, i32)>, usize), Error> {
    let lock = dos.Lock(directory, Access::Read)?;
    let mut control = ExAllControl::new(dos, &lock, size, data, pattern)?;
    let (mut entries, mut calls) = (Vec::new(), 0);
    while let Some(batch) = dos.ExAll(&mut control)? {
        calls += 1;
        for entry in batch {
            entries.push((entry.name().to_bytes().to_vec(), entry.entry_type().unwrap_or(0), entry.size().map_or(-1, |size| size as i32)));
        }
    }
    // An ended scan stays ended.
    if dos.ExAll(&mut control)?.is_some() {
        return Err(code(0));
    }
    entries.sort();
    Ok((entries, calls))
}

const FILES: usize = 40;

fn exall(dos: &Dos) -> crate::Check {
    println!("ndk: dos ExAll");
    let failed = |error: Error| error.to_string();
    let file = |index: usize| std::ffi::CString::new(format!("RAM:ndkdos/ex/f{index:02}")).map_err(|error| error.to_string());
    for index in 0..FILES {
        let _ = dos.DeleteFile(&file(index)?);
    }
    for name in [c"RAM:ndkdos/ex/sub", c"RAM:ndkdos/ex", c"RAM:ndkdos/empty"] {
        let _ = dos.DeleteFile(name);
    }
    drop(dos.CreateDir(c"RAM:ndkdos/ex").map_err(failed)?);
    drop(dos.CreateDir(c"RAM:ndkdos/ex/sub").map_err(failed)?);
    drop(dos.CreateDir(c"RAM:ndkdos/empty").map_err(failed)?);
    for index in 0..FILES {
        make(dos, &file(index)?, index)?;
    }
    dos.SetComment(&file(7)?, c"seventh").map_err(failed)?;
    dos.SetProtection(&file(8)?, t::FIBF_ARCHIVE as i32).map_err(failed)?;
    let expected = listing(dos, c"RAM:ndkdos/ex")?;
    ensure!(expected.len() == FILES + 1);

    let directory = dos.Lock(c"RAM:ndkdos/ex", Access::Read).map_err(failed)?;
    if (40..47).contains(&dos.version()) {
        ensure!(ExAllControl::new(dos, &directory, 4096, ExAllType::Name, None).err() == Some(code(t::ERROR_ACTION_NOT_KNOWN)));
        println!("     refused with dos.library {}: skipped", dos.version());
        return Ok(());
    }
    for size in [0, 511, usize::MAX] {
        ensure!(ExAllControl::new(dos, &directory, size, ExAllType::Name, None).err() == Some(code(t::ERROR_BAD_NUMBER)));
    }
    let plain = dos.Lock(c"RAM:ndkdos/ex/f01", Access::Read).map_err(failed)?;
    ensure!(ExAllControl::new(dos, &plain, 4096, ExAllType::Name, None).err() == Some(code(t::ERROR_OBJECT_WRONG_TYPE)));
    drop(plain);

    // Every level gives the same names, and only what it includes.
    let names = |entries: &[(Vec<u8>, i32, i32)]| entries.iter().map(|entry| entry.0.clone()).collect::<Vec<_>>();
    for (data, small) in [(ExAllType::Name, 512), (ExAllType::Type, 512), (ExAllType::Size, 512), (ExAllType::Protection, 600), (ExAllType::Date, 1024), (ExAllType::Comment, 1024)] {
        let (entries, calls) = scan(dos, c"RAM:ndkdos/ex", small, data, None).map_err(failed)?;
        println!("     {data:?}: {} entries in {calls} calls of {small} bytes", entries.len());
        // 41 names of three letters alone fit in 512 bytes.
        ensure!((calls > 1 || data == ExAllType::Name) && names(&entries) == names(&expected));
        ensure!(data < ExAllType::Type || entries.iter().zip(&expected).all(|(entry, expected)| (entry.1 > 0) == (expected.1 > 0)));
        ensure!(if data < ExAllType::Size { entries.iter().all(|entry| entry.2 == -1) } else { entries.iter().zip(&expected).all(|(entry, expected)| entry.1 > 0 || entry.2 == expected.2) });
        ensure!(scan(dos, c"RAM:ndkdos/ex", 65536, data, None).map_err(failed)?.0 == entries);
    }
    let owner = scan(dos, c"RAM:ndkdos/ex", 4096, ExAllType::Owner, None);
    println!("     Owner: {:?}", owner.as_ref().map(|(entries, calls)| (entries.len(), *calls)));
    ensure!(if dos.version() < 39 { owner == Err(code(t::ERROR_BAD_NUMBER)) } else { owner.is_err() || owner.is_ok_and(|(entries, _)| names(&entries) == names(&expected)) });
    ensure!(scan(dos, c"RAM:ndkdos/empty", 512, ExAllType::Comment, None) == Ok((Vec::new(), 1)));

    // The typed fields of one entry.
    let before = free();
    for round in 0..30 {
        let mut control = ExAllControl::new(dos, &directory, 8192, ExAllType::Comment, Some(c"F0(7|8)")).map_err(failed)?;
        let mut seen = 0;
        while let Some(batch) = dos.ExAll(&mut control).map_err(failed)? {
            for entry in batch {
                let seventh = entry.name() == c"f07";
                ensure!(seventh || entry.name() == c"f08");
                ensure!(entry.entry_type().is_some_and(|kind| kind < 0) && entry.size() == Some(if seventh { 7 } else { 8 }));
                ensure!(entry.protection() == Some(if seventh { 0 } else { t::FIBF_ARCHIVE }) && entry.date().is_some_and(|date| date.ds_Days > 0 || dos.DateStamp().ds_Days == 0));
                ensure!(entry.comment() == Some(if seventh { c"seventh" } else { c"" }) && entry.owner_uid().is_none() && entry.owner_gid().is_none());
                // SAFETY: the entry is in the buffer and filled as far as its comment.
                ensure!(unsafe { entry.as_raw().as_ref().ed_Size } == entry.size().unwrap_or(0));
                seen += 1;
            }
        }
        ensure!(seen == 2);
        drop(control);
        ensure!(scan(dos, c"RAM:ndkdos/ex", 2048, ExAllType::Name, Some(c"f1#?")).map_err(failed)?.0.len() == 10);
        ensure!(scan(dos, c"RAM:ndkdos/ex", 2048, ExAllType::Name, Some(c"#?")).map_err(failed)?.0.len() == FILES + 1);
        ensure!(scan(dos, c"RAM:ndkdos/ex", 2048, ExAllType::Name, Some(c"nothing")).map_err(failed)?.0.is_empty());

        // A scan left after its first call, dropped and ended by name.
        for end in [false, true] {
            let mut control = ExAllControl::new(dos, &directory, 512, ExAllType::Comment, None).map_err(failed)?;
            let first = dos.ExAll(&mut control).map_err(failed)?.ok_or("no first call")?.count();
            ensure!(first < FILES);
            match dos.v39() {
                Some(v39) if end => v39.ExAllEnd(control),
                _ => drop(control),
            }
            if round == 0 {
                println!("     left after {first} entries");
            }
        }
        // The lock and the directory are as they were.
        ensure!(scan(dos, c"RAM:ndkdos/ex", 2048, ExAllType::Size, None).map_err(failed)?.0 == expected);
        ensure!(listing(dos, c"RAM:ndkdos/ex")? == expected);
    }
    println!("     {} bytes fewer free after 30 rounds", before.wrapping_sub(free()) as i32);
    ensure!(free() + 2000 > before);

    // The boot volume, whose handler may have no ExAll of its own: DOS reads it with ExNext then.
    let boot = listing(dos, c"SYS:")?;
    let (found, calls) = scan(dos, c"SYS:", 1024, ExAllType::Size, None).map_err(failed)?;
    println!("     SYS: {} entries in {calls} calls", found.len());
    ensure!(names(&found) == names(&boot));
    {
        // Left unfinished there too.
        let boot = dos.Lock(c"SYS:", Access::Read).map_err(failed)?;
        let mut control = ExAllControl::new(dos, &boot, 512, ExAllType::Comment, None).map_err(failed)?;
        let _ = dos.ExAll(&mut control).map_err(failed)?.map(Iterator::count);
    }
    drop(directory);
    Ok(())
}

/// Owners forgotten are given back when the handle they were made from is
/// dropped: a search and a scan let go of their directory, notifications of
/// their signals, and objects, arguments and a program of their memory.
fn forgotten(dos: &Dos, exec: &Exec) -> crate::Check {
    println!("ndk: dos owners forgotten, then their handle dropped");
    let failed = |error: Error| error.to_string();
    // A shared lock on the directory, as a search or a scan holds, keeps an exclusive one out.
    let directory_held = || dos.Lock(c"RAM:ndkdos/ex", Access::Write).is_err();
    ensure!(!directory_held());

    let other = Dos::open(37).map_err(crate::text)?;
    std::mem::forget(other.MatchFirst(c"RAM:ndkdos/ex/f0#?", 64, 0, 0).map_err(failed)?);
    let held = directory_held();
    drop(other);
    if !held || directory_held() {
        return Err(format!("MatchFirst: directory locked {held} while forgotten, {} after the handle", directory_held()));
    }

    // A scan in progress, a large one not started, and the lock they read.
    if !(40..47).contains(&dos.version()) {
        let other = Dos::open(37).map_err(crate::text)?;
        let lock = other.Lock(c"RAM:ndkdos/ex", Access::Read).map_err(failed)?;
        let mut scan = ExAllControl::new(&other, &lock, 512, ExAllType::Comment, None).map_err(failed)?;
        // Some entries, not all: the scan is left in progress.
        let first = other.ExAll(&mut scan).map_err(failed)?.map_or(0, Iterator::count);
        let before = free();
        let large = ExAllControl::new(&other, &lock, 65_536, ExAllType::Name, None).map_err(failed)?;
        let with_large = free();
        std::mem::forget(large);
        std::mem::forget(scan);
        std::mem::forget(lock);
        let held = directory_held();
        drop(other);
        let (after, free_after) = (directory_held(), free());
        if !(1..FILES).contains(&first) || !held || after || with_large + 65_536 > before || free_after + 2048 < before {
            return Err(format!("ExAll: {first} entries first; directory locked {held} while forgotten, {after} after; free {before}, {with_large} with the large scan, {free_after} after"));
        }
    }

    // Notifications hold a signal of this task each, by signal or by port,
    // and when ended tell of no change.
    let me = exec.FindTask(None).ok_or("FindTask(NULL) returned NULL")?;
    // SAFETY: the calling task's own structure, read only.
    let signals = || unsafe { (*me.as_ptr()).tc_SigAlloc };
    let before = signals();
    let other = Dos::open(37).map_err(crate::text)?;
    std::mem::forget(other.StartNotify(c"RAM:ndkdos/ex/f00", NotifyBy::Signal, 0, 0).map_err(failed)?);
    std::mem::forget(other.StartNotify(c"RAM:ndkdos/ex", NotifyBy::Message, 0, 0).map_err(failed)?);
    let held = signals();
    drop(other);
    let bits = held & !before;
    exec.SetSignal(0, bits);
    make(dos, c"RAM:ndkdos/ex/f00", 0)?;
    let told = arrives(dos, || exec.SetSignal(0, 0) & bits != 0);
    if bits.count_ones() != 2 || signals() != before || told {
        return Err(format!("StartNotify: signals {before:#x}, {held:#x} while forgotten, {:#x} after the handle; told of a change after {told}", signals()));
    }

    // Objects, parsed arguments and a loaded program hold memory.
    let path = std::env::current_exe().map_err(crate::text)?;
    let program = std::ffi::CString::new(path.to_str().ok_or("program name")?).map_err(crate::text)?;
    // One long argument on a line, which ReadArgs copies into memory of its own.
    let line = format!("{}\n", "n".repeat(200));
    let file = dos.Open(c"RAM:ndkdos/args", OpenMode::New).map_err(failed)?;
    ensure!(dos.Write(&file, line.as_bytes()) == Ok(line.len()));
    dos.Close(file).map_err(failed)?;
    let before = free();
    let other = Dos::open(37).map_err(crate::text)?;
    for _ in 0..40 {
        std::mem::forget(other.AllocDosObject(DosObjectType::Fib).ok_or("AllocDosObject failed")?);
    }
    let objects = free();
    let mut array = [0i32; 1];
    for _ in 0..16 {
        let file = dos.Open(c"RAM:ndkdos/args", OpenMode::Old).map_err(failed)?;
        // SAFETY: the file stays open until the process's own input is selected again below.
        let input = unsafe { amiga_sys::dos::SelectInput(dos.as_raw(), file.as_raw()) };
        let parsed = other.ReadArgs(c"NAME/A", &mut array);
        // SAFETY: this is the input stream the process had.
        unsafe { amiga_sys::dos::SelectInput(dos.as_raw(), input) };
        std::mem::forget(parsed.map_err(failed)?);
    }
    let parsed = free();
    // SAFETY: this program's own file is a load module the linker wrote; nothing runs in the copy.
    std::mem::forget(unsafe { other.LoadSeg(&program) }.map_err(failed)?);
    let loaded = free();
    drop(other);
    let after = free();
    if before < objects + 40 * 260 || objects < parsed + 16 * 200 || parsed < loaded + 10_000 || after + 4096 < before {
        return Err(format!("objects, arguments, program: free {before}, {objects} with the objects, {parsed} with the arguments, {loaded} with the program, {after} after the handle"));
    }
    Ok(())
}

fn matching(dos: &Dos, exec: &Exec) -> crate::Check {
    println!("ndk: dos MatchFirst");
    let failed = |error: Error| error.to_string();
    for (strlen, flags, breaks) in [(32768, 0, 0), (0, t::APF_ITSWILD as u8, 0), (0, t::APF_DODIR as u8, 0), (0, t::APF_NOMEMERR as u8, 0), (0, 0, 1), (0, 0, t::SIGBREAKF_CTRL_C | 0x10000)] {
        ensure!(dos.MatchFirst(c"RAM:ndkdos/ex/#?", strlen, flags, breaks).err() == Some(code(t::ERROR_BAD_NUMBER)));
    }
    let before = free();
    for round in 0..30 {
        // Ten files, with their full paths.
        let mut anchor = dos.MatchFirst(c"RAM:ndkdos/ex/f0#?", 64, 0, 0).map_err(failed)?;
        ensure!(u32::from(anchor.flags()) & t::APF_ITSWILD != 0 && anchor.found_break() == 0);
        let mut found = 0;
        loop {
            let path = anchor.path().to_bytes();
            ensure!(path.len() == 17 && path[..14].eq_ignore_ascii_case(b"RAM:ndkdos/ex/") && path[14..16] == *b"f0");
            ensure!(anchor.info().fib_DirEntryType < 0 && anchor.info().fib_FileName[..4] == [path[14] as _, path[15] as _, path[16] as _, 0]);
            // A file is not entered.
            anchor.set_flags(t::APF_DODIR as u8);
            ensure!(u32::from(anchor.flags()) & t::APF_DODIR == 0);
            found += 1;
            if !dos.MatchNext(&mut anchor).map_err(failed)? {
                break;
            }
        }
        ensure!(found == 10 && dos.MatchNext(&mut anchor) == Ok(false));
        dos.MatchEnd(anchor);

        // No room for the path: the names alone.
        let mut anchor = dos.MatchFirst(c"RAM:ndkdos/ex/f1#?", 0, 0, 0).map_err(failed)?;
        ensure!(anchor.path().is_empty() && anchor.info().fib_FileName[0] == b'f');
        ensure!(dos.MatchNext(&mut anchor) == Ok(true));
        // Dropped with the search open.
        drop(anchor);
        let none = dos.MatchFirst(c"RAM:ndkdos/ex/zz#?", 64, 0, 0).map(|_| ());
        let short = dos.MatchFirst(c"RAM:ndkdos/ex/f0#?", 4, 0, 0).map(|_| ());
        ensure!(none.is_err() && none != Err(code(0)));

        // A directory entered: every entry in it, then the directory again.
        let mut anchor = dos.MatchFirst(c"RAM:ndkdos/ex", 128, 0, 0).map_err(failed)?;
        ensure!(anchor.info().fib_DirEntryType > 0 && u32::from(anchor.flags()) & t::APF_ITSWILD == 0);
        anchor.set_flags(t::APF_DODIR as u8);
        ensure!(u32::from(anchor.flags()) & t::APF_DODIR != 0);
        let (mut inside, mut left) = (0, 0);
        while dos.MatchNext(&mut anchor).map_err(failed)? {
            if u32::from(anchor.flags()) & t::APF_DIDDIR != 0 {
                anchor.set_flags(0);
                ensure!(u32::from(anchor.flags()) & t::APF_DIDDIR == 0);
                left += 1;
            } else {
                inside += 1;
            }
        }
        ensure!(inside == FILES + 1 && left == 1);
        drop(anchor);

        // A break signal that is already there.
        exec.SetSignal(t::SIGBREAKF_CTRL_D, t::SIGBREAKF_CTRL_D);
        let broken = dos.MatchFirst(c"RAM:ndkdos/ex/#?", 64, 0, t::SIGBREAKF_CTRL_D).map(|mut anchor| (dos.MatchNext(&mut anchor), anchor.found_break()));
        let pending = exec.SetSignal(0, t::SIGBREAKF_CTRL_D) & t::SIGBREAKF_CTRL_D != 0;
        if round == 0 {
            println!("     no match: {none:?}; path too long for its buffer: {short:?}; break: {broken:?}, signal still set {pending}");
        }
    }
    println!("     {} bytes fewer free after 30 rounds", before.wrapping_sub(free()) as i32);
    ensure!(free() + 2000 > before);

    for index in 0..FILES {
        let name = std::ffi::CString::new(format!("RAM:ndkdos/ex/f{index:02}")).map_err(|error| error.to_string())?;
        let _ = dos.SetProtection(&name, 0);
        ensure!(dos.DeleteFile(&name) == Ok(()));
    }
    for name in [c"RAM:ndkdos/ex/sub", c"RAM:ndkdos/ex", c"RAM:ndkdos/empty"] {
        ensure!(dos.DeleteFile(name) == Ok(()));
    }
    Ok(())
}
