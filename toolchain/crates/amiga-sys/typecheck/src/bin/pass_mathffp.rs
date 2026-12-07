//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Mathffp;

fn check(ffp: &Mathffp) -> Option<i32> {
    let quotient: u32 = ffp.SPDiv(ffp.SPFlt(2), ffp.SPFlt(6))?;
    let sum = ffp.SPAdd(quotient, ffp.SPNeg(ffp.SPAbs(quotient)));
    let _ = (ffp.SPSub(sum, quotient), ffp.SPMul(sum, quotient), ffp.SPFloor(sum), ffp.SPCeil(sum));
    let _ = (ffp.SPCmp(sum, quotient), ffp.SPTst(sum));
    Some(ffp.SPFix(sum))
}
fn main() {}
