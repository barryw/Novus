//@ pass
// A Copper list made at run time is checked when it is made.
#![forbid(unsafe_code)]
use amiga::game::{CopperList, CopperOp};

fn main() {
    let ops: Vec<CopperOp> = (0..16u16)
        .flat_map(|step| [CopperOp::Wait { line: step * 16, x: 0 }, CopperOp::Move { register: 0x180, value: step }])
        .collect();
    assert!(CopperList::new(&ops).is_some());
    assert!(CopperList::new(&[CopperOp::Move { register: 0x096, value: 0 }]).is_none());
}
