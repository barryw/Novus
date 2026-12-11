//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, AnchorPath, Args, ConsoleMode, DateFormat, DosEntry, DosEntryType, DosListLock, DosObject, DosObjectType, Error, ExAllControl, ExAllEntry, ExAllType, File, FileInfo, Lock, Notify, NotifyBy, OpenMode, Pattern, PatternNoCase, SeekFrom, SegList};
use core::ffi::CStr;
use core::ptr::NonNull;

fn locks<'a>(dos: &'a Dos, directory: &'a Lock<'a>) -> Result<File<'a>, Error> {
    let created: Lock = dos.CreateDir(c"RAM:new")?;
    let copy: Lock = dos.DupLock(directory)?;
    let parent: Option<Lock> = dos.ParentDir(directory)?;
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
    // SAFETY: from_raw below takes the arguments back.
    let kept: NonNull<t::RDArgs> = unsafe { dos.ReadArgs(c"FROM/A,ALL/S", &mut array)?.into_raw() };
    // SAFETY: compile-only.
    let back: Args = unsafe { Args::from_raw(dos, kept) }?;
    let position: Option<usize> = dos.FindArg(c"FROM/A,ALL/S", c"ALL");
    let number: Option<(usize, i32)> = dos.StrToLong(c" 42");
    Ok(())
}

fn objects(dos: &Dos) -> Option<()> {
    let object: DosObject = dos.AllocDosObject(DosObjectType::ExAllControl)?;
    let _: (NonNull<core::ffi::c_void>, DosObjectType) = (object.as_raw(), object.kind());
    dos.FreeDosObject(object);
    // SAFETY: from_raw below takes the object back.
    let kept = unsafe { dos.AllocDosObject(DosObjectType::Fib)?.into_raw() };
    // SAFETY: compile-only.
    let back: DosObject = unsafe { DosObject::from_raw(dos, DosObjectType::Fib, kept) }?;
    for kind in [DosObjectType::FileHandle, DosObjectType::StdPkt, DosObjectType::RdArgs] {
        dos.AllocDosObject(kind)?;
    }
    // SAFETY: compile-only.
    let program: SegList = unsafe { dos.LoadSeg(c"C:Dir") }.ok()?;
    let list: t::BPTR = program.as_raw();
    dos.UnLoadSeg(program);
    // SAFETY: compile-only; from_raw below takes the program back.
    let kept: t::BPTR = unsafe { dos.LoadSeg(c"C:Dir").ok()?.into_raw() };
    // SAFETY: compile-only.
    let back: SegList = unsafe { SegList::from_raw(dos, kept) }.ok()?;
    // The vectors the review table marks safe.
    let _: (u32, i32) = (dos.MaxCli(), dos.CheckSignal(t::SIGBREAKF_CTRL_C as i32));
    let _: Error = Error::NO_STREAM;
    Some(())
}

fn lists<'a>(dos: &'a Dos, kept: Lock<'a>) -> Option<Lock<'a>> {
    let list: DosListLock = dos.LockDosList(t::LDF_VOLUMES | t::LDF_ASSIGNS | t::LDF_READ)?;
    let flags: u32 = list.flags();
    let head: NonNull<t::DosList> = list.as_raw();
    // The C loop, with the entry before in hand.
    let mut entry: Option<DosEntry> = None;
    let mut name = [0u8; 32];
    while let Some(next) = dos.NextDosEntry(&list, entry, t::LDF_VOLUMES) {
        let kind: Option<DosEntryType> = next.entry_type();
        let copied: &[u8] = next.name(&mut name);
        let task: Option<NonNull<t::MsgPort>> = next.task();
        let date: Option<t::DateStamp> = next.volume_date();
        let disk: Option<i32> = next.disk_type();
        let raw: NonNull<t::DosList> = next.as_raw();
        entry = Some(next);
    }
    // The same as an iterator; entries are copies and can be kept while the list is locked.
    let assigns = list.entries(t::LDF_ASSIGNS);
    let mut locks = [t::BPTR::NULL; 4];
    for assign in assigns {
        let count: usize = assign.locks(&mut locks);
        let path: Option<&[u8]> = assign.assign_name(&mut name);
    }
    let found: Option<DosEntry> = dos.FindDosEntry(&list, None, c"SYS", t::LDF_ASSIGNS);
    let again: Option<DosEntry> = dos.FindDosEntry(&list, found, c"SYS", t::LDF_ASSIGNS | t::LDF_VOLUMES);
    // Locks nest, and one may be had only if the list is free.
    let nested: Option<DosListLock> = dos.AttemptLockDosList(t::LDF_DEVICES | t::LDF_WRITE);
    drop(nested);
    dos.UnLockDosList(list);
    let list = dos.LockDosList(t::LDF_DEVICES | t::LDF_READ)?;
    // SAFETY: compile-only.
    let head = unsafe { list.into_raw() };
    // SAFETY: compile-only.
    let _: Option<DosListLock> = unsafe { DosListLock::from_raw(dos, t::LDF_DEVICES | t::LDF_READ, head) };

    // An assign takes its lock on success and hands it back on failure.
    let back: Lock = match dos.AssignLock(c"WORK", Some(kept)) {
        Ok(()) => dos.Lock(c"RAM:", Access::Read).ok()?,
        Err((error, lock)) => lock?,
    };
    let cancelled: Result<(), (Error, Option<Lock>)> = dos.AssignLock(c"WORK", None);
    let back: Lock = match dos.AssignAdd(c"WORK", back) {
        Ok(()) => dos.Lock(c"RAM:", Access::Read).ok()?,
        Err((error, lock)) => lock,
    };
    let removed: Result<(), Error> = dos.RemAssignList(c"WORK", &back);
    let late: Result<(), Error> = dos.AssignLate(c"LATER", c"DF0:c");
    let path: Result<(), Error> = dos.AssignPath(c"EACH", c"DF0:c");
    Some(back)
}

fn watches(dos: &Dos, exec: &Exec) -> Result<(), Error> {
    let by_signal: Notify = dos.StartNotify(c"RAM:file", NotifyBy::Signal, t::NRF_NOTIFY_INITIAL, 1)?;
    let by_message: Notify = dos.StartNotify(c"RAM:", NotifyBy::Message, t::NRF_WAIT_REPLY | t::NRF_NOTIFY_INITIAL, 2)?;
    let arrived: u32 = exec.Wait(by_signal.signal_mask() | by_message.signal_mask());
    while by_message.take_message() {}
    let request: NonNull<t::NotifyRequest> = by_message.as_raw();
    dos.EndNotify(by_message);
    drop(by_signal);
    Ok(())
}

fn scans(dos: &Dos, directory: &Lock) -> Result<u32, Error> {
    let mut control: ExAllControl = ExAllControl::new(dos, directory, ExAllControl::MIN_SIZE, ExAllType::Owner, Some(c"#?.info"))?;
    let raw: NonNull<t::ExAllControl> = control.as_raw();
    let mut bytes = 0;
    while let Some(entries) = dos.ExAll(&mut control)? {
        for entry in entries {
            let entry: ExAllEntry = entry;
            let name: &CStr = entry.name();
            let kind: Option<i32> = entry.entry_type();
            let protection: Option<u32> = entry.protection();
            let date: Option<t::DateStamp> = entry.date();
            let comment: Option<&CStr> = entry.comment();
            let owner: (Option<u16>, Option<u16>) = (entry.owner_uid(), entry.owner_gid());
            let data: NonNull<t::ExAllData> = entry.as_raw();
            bytes += entry.size().unwrap_or(0);
        }
    }
    // Left before its end: by dropping, or by name from V39.
    let mut early = ExAllControl::new(dos, directory, 4096, ExAllType::Name, None)?;
    let first: usize = dos.ExAll(&mut early)?.map_or(0, Iterator::count);
    match dos.v39() {
        Some(v39) => v39.ExAllEnd(early),
        None => drop(early),
    }
    // The lock is free again once the scan is gone.
    let again: FileInfo = dos.Examine(directory)?;

    let mut anchor: AnchorPath = dos.MatchFirst(c"RAM:#?", 256, (t::APF_DOWILD | t::APF_DODOT | t::APF_FollowHLinks) as u8, t::SIGBREAKF_CTRL_C)?;
    loop {
        let path: &CStr = anchor.path();
        let (size, flags, broke): (i32, u8, u32) = (anchor.info().fib_Size, anchor.flags(), anchor.found_break());
        let raw: NonNull<t::AnchorPath> = anchor.as_raw();
        anchor.set_flags(t::APF_DODIR as u8);
        let more: bool = dos.MatchNext(&mut anchor)?;
        if !more {
            break;
        }
    }
    dos.MatchEnd(anchor);
    Ok(bytes)
}

fn main() {
    let _ = (lists as fn(_, _) -> _, watches as fn(_, _) -> _, scans as fn(_, _) -> _);
    let _ = (locks as fn(_, _) -> _, files as fn(_, _) -> _, text as fn(_) -> _, arguments as fn(_) -> _, objects as fn(_) -> _);
}
