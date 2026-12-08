//@ fail: a sprite is at most 16
use amiga::game::{Sprite, sprite};

static S: Sprite = sprite! {
    "11111111111111111",
};

fn main() {}
