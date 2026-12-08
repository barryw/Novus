//@ fail: `DMACON` ($096) belongs to the system
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE DMACON, 0x0100;
};

fn main() {}
