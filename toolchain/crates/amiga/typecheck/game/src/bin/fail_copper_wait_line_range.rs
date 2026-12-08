//@ fail: WAIT line 300 is out of range
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    WAIT 300, 0;
};

fn main() {}
