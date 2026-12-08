//@ fail: row 2 is empty
use amiga::game::{Sprite, sprite};

static S: Sprite = sprite! {
    "11",
    "",
};

fn main() {}
