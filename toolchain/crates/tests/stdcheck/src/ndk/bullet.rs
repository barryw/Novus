//! bullet.library: the glyph engine guard.

use crate::Check;
use amiga_sys::Bullet;

pub fn check() -> Check {
    let Ok(bullet) = Bullet::open(37) else {
        println!("ndk: bullet skipped");
        return Ok(());
    };
    let engine = bullet.OpenEngine().ok_or("OpenEngine failed")?;
    let second = bullet.OpenEngine().ok_or("second OpenEngine failed")?;
    ensure!(engine.as_raw() != second.as_raw());
    bullet.CloseEngine(second);
    // An engine taken out of its guard and put back is closed once.
    // SAFETY: the next line takes it back.
    let raw = unsafe { engine.into_raw() };
    // SAFETY: into_raw gave up the engine, which this guard now owns.
    drop(unsafe { amiga_sys::bullet::Engine::from_raw(&bullet, raw) });
    // Dropping closes: contexts can be made without end.
    for _ in 0..256 {
        ensure!(bullet.OpenEngine().is_some());
    }
    Ok(())
}
