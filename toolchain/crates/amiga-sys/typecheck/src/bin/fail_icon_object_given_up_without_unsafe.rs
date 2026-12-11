//@ fail: call to unsafe function `amiga_sys::icon::DiskObject::<'a>::into_raw` is unsafe
// An icon given up is freed by nothing, not even at exit, so giving it up is
// the caller's promise to free it.
use amiga_sys::Icon;

fn main() {
    let Ok(icon) = Icon::open(37) else { return };
    let Some(object) = icon.GetDiskObject(None) else { return };
    let _ = object.into_raw();
}
