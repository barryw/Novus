//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

fn times(timer: &Timer, input: &Input) {
    let mut now = t::timeval { tv_secs: 0, tv_micro: 0 };
    let second = t::timeval { tv_secs: 1, tv_micro: 0 };
    timer.GetSysTime(&mut now);
    let _: bool = timer.AddTime(&mut now, &second) && timer.SubTime(&mut now, &second);
    let _: Option<core::cmp::Ordering> = timer.CmpTime(&now, &second);
    let mut ticks = t::EClockVal { ev_hi: 0, ev_lo: 0 };
    let _: u32 = timer.ReadEClock(&mut ticks);
    let _: u16 = input.PeekQualifier();
}

fn devices(timer: *mut t::Device, input: *mut t::Device) {
    // SAFETY: compile-only. A device handle has no `open`.
    let (timer, input) = unsafe { (Timer::from_raw(timer), Input::from_raw(input)) };
    times(&timer, &input);
}

fn main() {
    let _ = devices as fn(_, _);
}
