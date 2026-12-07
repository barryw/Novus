//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, Args, ConsoleMode, DateFormat, DosObject, DosObjectType, Error, File, FileInfo, Lock, OpenMode, Pattern, PatternNoCase, SeekFrom, SegList};
use core::ffi::CStr;
use core::ptr::NonNull;

fn locks<'a>(dos: &'a Dos, directory: &'a Lock<'a>) -> Result<File<'a>, Error> {
    let created: Lock = dos.CreateDir(c"RAM:new")?;
    let copy: Lock = dos.DupLock(directory)?;
    let parent: Option<Lock> = dos.ParentDir(directory);
    let same: i32 = dos.SameLock(&copy, directory)?;
    let device: bool = dos.SameDevice(&copy, directory);
    let volume: t::InfoData = dos.Info(directory)?;
    let mut buffer = [0u8; 64];
    let name: &CStr = dos.NameFromLock(directory, &mut buffer)?;
    let inside: Result<bool, Error> = dos.CurrentDir(directory, || dos.Lock(c"file", Access::Read).is_ok());
    dos.Rename(c"RAM:old", c"RAM:new")?;
    dos.SetComment(c"RAM:new", c"comment")?;
    dos.SetProtection(c"RAM:new", t::FIBF_ARCHIVE as i32)?;
    dos.SetFileDate(c"RAM:new", &dos.DateStamp())?;
    let filing: bool = dos.IsFileSystem(c"RAM:");

    let mut info: FileInfo = dos.Examine(directory)?;
    while dos.ExNext(directory, &mut info)? {
        let _: (i32, i32, &[u8; 108], NonNull<t::FileInfoBlock>) = (info.fib_Size, info.fib_DirEntryType, &info.fib_FileName, info.as_raw());
    }
    // A failed OpenFromLock hands the lock back.
    match dos.OpenFromLock(copy) {
        Ok(file) => Ok(file),
        Err((error, copy)) => {
            dos.UnLock(copy);
            Err(error)
        }
    }
}

fn files(dos: &Dos, file: &File) -> Result<(), Error> {
    let lock: Lock = dos.DupLockFromFH(file)?;
    let parent: Lock = dos.ParentOfFH(file)?;
    let info: FileInfo = dos.ExamineFH(file)?;
    let mut buffer = [0u8; 64];
    let name: &CStr = dos.NameFromFH(file, &mut buffer)?;
    let size: i32 = dos.SetFileSize(file, 0, SeekFrom::End)?;
    let byte: Option<u8> = dos.FGetC(file);
    let back: bool = dos.UnGetC(file, None) && dos.UnGetC(file, Some(b'x'));
    dos.FPutC(file, b'x')?;
    dos.FPuts(file, c"text")?;
    let line: Option<&CStr> = dos.FGets(file, &mut buffer)?;
    let blocks: usize = dos.FRead(file, &mut buffer, 4) + dos.FWrite(file, b"12345678", 4);
    dos.Flush(file)?;
    let written: usize = dos.WriteChars(b"bytes")?;
    dos.PutStr(c"text")
}

fn text(dos: &Dos) -> Result<(), Error> {
    let mut buffer = [0u8; 80];
    let length: usize = dos.Fault(dos.IoErr(), c"header", &mut buffer);
    let printed: bool = dos.PrintFault(dos.SetIoErr(0), c"header");
    let program: &CStr = dos.GetProgramName(&mut buffer)?;
    let set: bool = dos.SetProgramName(program);
    let prompt: &CStr = dos.GetPrompt(&mut buffer)?;
    let set: bool = dos.SetPrompt(prompt);
    let current: &CStr = dos.GetCurrentDirName(&mut buffer)?;
    let set: bool = dos.SetCurrentDirName(current);

    let (mut day, mut date, mut time) = ([0u8; 16], [0u8; t::LEN_DATSTRING as usize], [0u8; 16]);
    let mut stamp: t::DateStamp = dos.DateStamp();
    let written: bool = dos.DateToStr(&stamp, DateFormat::Def, true, Some(&mut day), Some(&mut date), Some(&mut time));
    let written: bool = dos.DateToStr(&stamp, DateFormat::Int, false, None, None, None);
    let read: bool = dos.StrToDate(&mut stamp, DateFormat::Usa, true, Some(c"Monday"), Some(c"12:00:00"));
    let read: bool = dos.StrToDate(&mut stamp, DateFormat::Cdn, false, None, None);

    dos.SetVar(c"name", b"value", t::GVF_LOCAL_ONLY)?;
    let length: usize = dos.GetVar(c"name", &mut buffer, t::GVF_LOCAL_ONLY | t::GVF_BINARY_VAR)?;
    dos.DeleteVar(c"name", t::LV_VAR)?;

    let mut tokens = [0u8; 64];
    if let Some((pattern, wild)) = dos.ParsePattern(c"#?.info", &mut tokens) {
        let _: (&Pattern, bool, bool) = (&pattern, wild, dos.MatchPattern(&pattern, c"Disk.info"));
    }
    if let Some((pattern, wild)) = dos.ParsePatternNoCase(c"#?.info", &mut tokens) {
        let _: (&PatternNoCase, bool, bool) = (&pattern, wild, dos.MatchPatternNoCase(&pattern, c"Disk.info"));
    }
    let file: &CStr = dos.FilePart(c"RAM:dir/file");
    let directory: &[u8] = dos.PathPart(c"RAM:dir/file");
    let mut path = [0u8; 64];
    let added: bool = dos.AddPart(&mut path, file);
    Ok(())
}

fn arguments(dos: &Dos) -> Result<(), Error> {
    let mut array = [0i32; 2];
    let args: Args = dos.ReadArgs(c"FROM/A,ALL/S", &mut array)?;
    let _: (NonNull<t::RDArgs>, bool) = (args.as_raw(), array[1] != 0);
    dos.FreeArgs(args);
    let kept: NonNull<t::RDArgs> = dos.ReadArgs(c"FROM/A,ALL/S", &mut array)?.into_raw();
    // SAFETY: compile-only.
    drop(unsafe { Args::from_raw(dos, kept) });
    let position: Option<usize> = dos.FindArg(c"FROM/A,ALL/S", c"ALL");
    let number: Option<(usize, i32)> = dos.StrToLong(c" 42");
    Ok(())
}

fn objects(dos: &Dos) -> Option<()> {
    let object: DosObject = dos.AllocDosObject(DosObjectType::ExAllControl)?;
    let _: (NonNull<core::ffi::c_void>, DosObjectType) = (object.as_raw(), object.kind());
    dos.FreeDosObject(object);
    let kept = dos.AllocDosObject(DosObjectType::Fib)?.into_raw();
    // SAFETY: compile-only.
    drop(unsafe { DosObject::from_raw(dos, DosObjectType::Fib, kept) });
    for kind in [DosObjectType::FileHandle, DosObjectType::StdPkt, DosObjectType::RdArgs] {
        dos.AllocDosObject(kind)?;
    }
    // SAFETY: compile-only.
    let program: SegList = unsafe { dos.LoadSeg(c"C:Dir") }.ok()?;
    let list: t::BPTR = program.as_raw();
    dos.UnLoadSeg(program);
    // SAFETY: compile-only.
    let kept: t::BPTR = unsafe { dos.LoadSeg(c"C:Dir") }.ok()?.into_raw();
    // SAFETY: compile-only.
    drop(unsafe { SegList::from_raw(dos, kept) });
    // The vectors the review table marks safe.
    let _: (u32, i32) = (dos.MaxCli(), dos.CheckSignal(t::SIGBREAKF_CTRL_C as i32));
    let _: Error = Error::NO_STREAM;
    Some(())
}

fn main() {
    let _ = (locks as fn(_, _) -> _, files as fn(_, _) -> _, text as fn(_) -> _, arguments as fn(_) -> _, objects as fn(_) -> _);
}
