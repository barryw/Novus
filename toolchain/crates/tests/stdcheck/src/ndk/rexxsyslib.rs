//! `rexxsyslib.library`: the reviewed methods of `amiga_sys::Rexxsyslib`.

use crate::Check;
use amiga_sys::types as t;

pub fn check() -> Check {
    let Ok(rexx) = amiga_sys::Rexxsyslib::open(37) else {
        println!("skipped");
        return Ok(());
    };

    // Argument strings keep their length and any NUL bytes.
    let command = rexx.CreateArgstring(b"say 'hello'").ok_or("CreateArgstring failed")?;
    ensure!(rexx.LengthArgstring(&command) == 11 && command.as_bytes() == b"say 'hello'");
    let binary = rexx.CreateArgstring(&[1, 0, 2, 0]).ok_or("CreateArgstring failed")?;
    ensure!(rexx.LengthArgstring(&binary) == 4 && binary.as_bytes() == [1, 0, 2, 0]);
    ensure!(binary.as_raw() != command.as_raw());
    rexx.DeleteArgstring(binary);
    let empty = rexx.CreateArgstring(b"").ok_or("CreateArgstring failed for no bytes")?;
    ensure!(rexx.LengthArgstring(&empty) == 0 && empty.as_bytes().is_empty());
    drop(empty);

    // The longest an argstring holds, and one byte more.
    let most: Vec<u8> = (0..65535u32).map(|index| index as u8).collect();
    let longest = rexx.CreateArgstring(&most).ok_or("CreateArgstring failed for 65535 bytes")?;
    ensure!(rexx.LengthArgstring(&longest) == 65535 && longest.as_bytes() == most);
    drop(longest);
    ensure!(rexx.CreateArgstring(&vec![b'x'; 65536]).is_none());
    ensure!(command.as_bytes() == b"say 'hello'");

    // Taken out of its guard, a string is released by the raw vector.
    let kept = rexx.CreateArgstring(b"kept").ok_or("CreateArgstring failed")?.into_raw();
    // SAFETY: into_raw gave the string up; it is wrapped again and released once.
    let kept = unsafe { amiga_sys::rexxsyslib::Argstring::from_raw(&rexx, kept) };
    ensure!(kept.as_bytes() == b"kept");
    drop(kept);

    // Dropping releases: making many strings does not use memory up.
    // SAFETY: AvailMem only reads the free lists.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) };
    let before = free();
    for _ in 0..2000 {
        ensure!(rexx.CreateArgstring(&most[..256]).is_some());
    }
    ensure!(free() + 16 * 1024 > before);

    // The base lock is released when dropped: it can be taken again.
    // SAFETY: not held already, held for no call at all, released here.
    let lock = unsafe { rexx.LockRexxBase() };
    rexx.UnlockRexxBase(lock);
    // SAFETY: as above.
    drop(unsafe { rexx.LockRexxBase() });
    ensure!(rexx.CreateArgstring(b"after the lock").is_some());
    rexx.DeleteArgstring(command);
    Ok(())
}
