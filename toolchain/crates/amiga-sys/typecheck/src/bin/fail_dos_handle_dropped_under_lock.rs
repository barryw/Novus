//@ fail: cannot move out of `dos` because it is borrowed
// The handle's drop releases what was made from it, so it may not go while
// an owner made from it lives, even one never used again.
use amiga_sys::Dos;
use amiga_sys::dos::Access;

fn check() {
    let dos = Dos::open(37).unwrap();
    let Ok(_lock) = dos.Lock(c"RAM:", Access::Read) else { return };
    drop(dos);
}
fn main() {}
