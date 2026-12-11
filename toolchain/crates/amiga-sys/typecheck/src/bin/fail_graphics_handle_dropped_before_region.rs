//@ fail: cannot move out of `gfx` because it is borrowed
#![allow(unused)]
use amiga_sys::Graphics;

// The handle gives back what was made from it and forgotten when it is
// dropped, so it must not go while a region made from it is still owned.
fn check() {
    let gfx = Graphics::open(37).unwrap();
    let region = gfx.NewRegion().unwrap();
    drop(gfx);
    drop(region);
}
fn main() {}
