//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

fn check(lowlevel: &Lowlevel) {
    let state: u32 = lowlevel.ReadJoyPort(1);
    let _: (u8, u32) = (lowlevel.GetLanguageSelection(), lowlevel.GetKey());
    let mut keys = [t::KeyQuery { kq_KeyCode: 0x45, kq_Pressed: 0 }; 2];
    lowlevel.QueryKeys(&mut keys);
    let mut context = t::EClockVal { ev_hi: 0, ev_lo: 0 };
    let _: u32 = lowlevel.ElapsedTime(&mut context);
}
fn main() {}
