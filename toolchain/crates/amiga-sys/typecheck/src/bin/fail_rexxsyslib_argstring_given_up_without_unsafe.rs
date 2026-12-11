//@ fail: call to unsafe function `Argstring::<'a>::into_raw` is unsafe
// A string given up is released by nothing, not even at exit, so giving it
// up is the caller's promise to release it.
use amiga_sys::Rexxsyslib;

fn main() {
    let Ok(rexx) = Rexxsyslib::open(37) else { return };
    let Some(string) = rexx.CreateArgstring(b"kept") else { return };
    let _ = string.into_raw();
}
