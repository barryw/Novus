//@ fail: every row must be the same width
use amiga::game::{Sprite, sprite};

static S: Sprite = sprite! {
    "1111",
    "111",
};

fn main() {}
