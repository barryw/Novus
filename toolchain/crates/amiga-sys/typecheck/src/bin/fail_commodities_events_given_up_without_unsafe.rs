//@ fail: call to unsafe function `IEvents::<'a>::into_raw` is unsafe
// A chain given up is freed by nothing, not even at exit, so giving it up is
// the caller's promise to free it.
use amiga_sys::Commodities;
use amiga_sys::commodities::InvertString;

fn main() {
    let Ok(cx) = Commodities::open(37) else { return };
    let Some(events) = InvertString(&cx, c"a", None) else { return };
    let _ = events.into_raw();
}
