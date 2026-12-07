//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::{Mathieeedoubbas, Mathieeedoubtrans};

fn check(bas: &Mathieeedoubbas, trans: &Mathieeedoubtrans) -> f64 {
    let mut cosine = 0.0f64;
    let sine: f64 = trans.IEEEDPSincos(&mut cosine, 0.5);
    let single: f32 = trans.IEEEDPTieee(sine);
    let _ = (trans.IEEEDPSqrt(sine), trans.IEEEDPPow(2.0, sine), trans.IEEEDPFieee(single));
    bas.IEEEDPDiv(bas.IEEEDPAdd(sine, cosine), bas.IEEEDPFlt(bas.IEEEDPFix(2.0)))
}
fn main() {}
