//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::{Mathieeesingbas, Mathieeesingtrans};

fn check(bas: &Mathieeesingbas, trans: &Mathieeesingtrans) -> f32 {
    let mut cosine = 0.0f32;
    let sine: f32 = trans.IEEESPSincos(&mut cosine, 0.5);
    let _ = (trans.IEEESPSqrt(sine), trans.IEEESPPow(2.0, sine), trans.IEEESPTieee(cosine));
    bas.IEEESPDiv(bas.IEEESPAdd(sine, cosine), bas.IEEESPFlt(bas.IEEESPFix(2.0)))
}
fn main() {}
