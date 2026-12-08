//@ fail: WAIT position 230 is out of range
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    WAIT 10, 230;
};

fn main() {}
