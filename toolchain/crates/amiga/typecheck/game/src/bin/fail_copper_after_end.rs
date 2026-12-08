//@ fail: nothing may follow END
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    END; MOVE COLOR00, 0;
};

fn main() {}
