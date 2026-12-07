//! asl.library: the requester guard. `AslRequest` waits for a user and is
//! not called.

use crate::Check;
use amiga_sys::asl::{Request, RequestType};
use amiga_sys::types as t;
use amiga_sys::{Asl, Exec};

pub fn check() -> Check {
    let Ok(asl) = Asl::open(37) else {
        println!("ndk: asl skipped");
        return Ok(());
    };
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: AvailMem takes any requirements.
    let free = || unsafe { exec.AvailMem(t::MEMF_ANY) };

    let file = asl.AllocAslRequest(RequestType::File).ok_or("no file requester")?;
    ensure!(file.kind() == RequestType::File);
    let font = asl.AllocAslRequest(RequestType::Font).ok_or("no font requester")?;
    ensure!(font.kind() == RequestType::Font && font.as_raw() != file.as_raw());
    asl.FreeAslRequest(font);
    // The screen mode requester came with V38.
    ensure!(asl.AllocAslRequest(RequestType::ScreenMode).is_some() == (asl.version() >= 38));
    // A requester taken out of its guard and put back is freed once.
    let raw = file.into_raw();
    // SAFETY: into_raw gave up the requester, which this guard now owns.
    drop(unsafe { Request::from_raw(&asl, raw, RequestType::File) });

    // Dropping frees: memory does not run down.
    let before = free();
    for _ in 0..512 {
        ensure!(asl.AllocAslRequest(RequestType::File).is_some());
        ensure!(asl.AllocAslRequest(RequestType::Font).is_some());
    }
    ensure!(before.saturating_sub(free()) < 16 * 1024);
    Ok(())
}
