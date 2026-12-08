//@ fail: is protected: the Copper writes $040-$07E only with COPCON's danger bit
use amiga::game::{CopperList, copper};

static C: CopperList = copper! {
    MOVE BLTCON0, 0x09F0;
};

fn main() {}
