//@ fail: value $10000 does not fit a 16-bit register
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE BPLCON1, 0x10000;
};

fn main() {}
