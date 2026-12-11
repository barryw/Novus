//@ fail: call to unsafe function `CxObj::<'a>::into_raw` is unsafe
// An object given up is deleted by nothing, not even at exit, so giving it up
// is the caller's promise to delete it.
use amiga_sys::Commodities;
use amiga_sys::commodities::CxFilter;

fn main() {
    let Ok(cx) = Commodities::open(37) else { return };
    let Some(filter) = CxFilter(&cx, None) else { return };
    let _ = filter.into_raw();
}
