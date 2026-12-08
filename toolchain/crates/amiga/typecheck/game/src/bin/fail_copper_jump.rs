//@ fail: `COPJMP1` ($088) belongs to the system
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE COPJMP1, 0;
};

fn main() {}
