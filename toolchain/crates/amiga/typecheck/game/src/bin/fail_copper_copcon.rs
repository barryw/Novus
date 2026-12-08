//@ fail: registers below $040 are protected (COPCON)
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE COPCON, 0x0002;
};

fn main() {}
