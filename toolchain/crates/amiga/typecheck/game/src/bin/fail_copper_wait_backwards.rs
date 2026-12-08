//@ fail: the beam only moves down the screen
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    WAIT 100, 0; MOVE COLOR00, 0xF00; WAIT 50, 0;
};

fn main() {}
