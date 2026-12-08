//@ fail: has `x`: use `.` for transparent
use amiga::game::{Sprite, sprite};

static S: Sprite = sprite! {
    "1x11",
};

fn main() {}
