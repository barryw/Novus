//@ fail: colour $FFF0 has more than 12 bits
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE COLOR01, 0xFFF0;
};

fn main() {}
