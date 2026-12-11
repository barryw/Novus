//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::bullet::Engine;

fn check(bullet: &Bullet) {
    let engine: Option<Engine<'_>> = bullet.OpenEngine();
    let engine = engine.unwrap();
    let raw: NonNull<t::GlyphEngine> = engine.as_raw();
    // SAFETY: compile-only.
    let error: u32 = unsafe { bullet.SetInfoA(engine.as_raw(), None) };
    bullet.CloseEngine(engine);
    // SAFETY: compile-only; the next line takes it back.
    let kept = unsafe { bullet.OpenEngine().unwrap().into_raw() };
    // SAFETY: compile-only.
    drop(unsafe { Engine::from_raw(bullet, kept) });
}
fn main() {}
