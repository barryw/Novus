//@ fail: cannot move out of `exec` because it is borrowed
// The handle's drop releases what was made from it, so it may not go while
// an owner made from it lives, even one never used again.
use amiga_sys::types as t;
use amiga_sys::Exec;

fn check() {
    let exec = Exec::open(37).unwrap();
    let _memory = exec.AllocMem(8, t::MEMF_ANY).unwrap();
    drop(exec);
}
fn main() {}
