//@ fail: SKIP is not available in a user copper list
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    SKIP 10, 0;
};

fn main() {}
