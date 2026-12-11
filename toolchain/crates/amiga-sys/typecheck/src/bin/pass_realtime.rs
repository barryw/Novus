//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::{ConductorState, LockType, NewPlayer, Player, RealTimeLock};
fn check(realtime: &Realtime) -> Result<(), i32> {
    let player: Player<'_> = realtime.CreatePlayerA(&NewPlayer { private_conductor: true, priority: -1, id: 7, ready: true, ext_sync: true })?;
    realtime.SetConductorState(&player, ConductorState::Running, 0)?;
    let _: bool = realtime.ExternalSync(&player, 0, 1200);
    let _: NonNull<t::Player> = player.as_raw();
    // SAFETY: compile-only.
    if let Some(lock) = unsafe { realtime.LockRealTime(LockType::Conductors) } {
        let lock: RealTimeLock<'_> = lock;
        let _: Option<NonNull<t::Conductor>> = realtime.FindConductor(&lock, c"Main");
        // SAFETY: compile-only.
        let _ = unsafe { realtime.NextConductor(None::<NonNull<t::Conductor>>) };
        realtime.UnlockRealTime(lock);
    }
    realtime.DeletePlayer(player);
    // SAFETY: compile-only.
    let _ = unsafe { realtime.CreatePlayerA(&NewPlayer::default())?.into_raw() };
    Ok(())
}
fn main() {}
