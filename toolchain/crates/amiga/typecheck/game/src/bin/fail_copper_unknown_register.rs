//@ fail: unknown custom chip register `COLOUR00`
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE COLOUR00, 0x000;
};

fn main() {}
