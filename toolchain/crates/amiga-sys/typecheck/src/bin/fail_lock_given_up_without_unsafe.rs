//@ fail: call to unsafe function `Lock::<'a>::into_raw` is unsafe
// A lock given up is released by nothing, not even at exit, so giving it up
// is the caller's promise to release it.
use amiga_sys::{Dos, dos::Access};

fn main() {
    let Ok(dos) = Dos::open(37) else { return };
    let Ok(lock) = dos.Lock(c"RAM:", Access::Read) else { return };
    let _ = lock.into_raw();
}
