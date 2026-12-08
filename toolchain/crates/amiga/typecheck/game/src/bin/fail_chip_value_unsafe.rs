//@ fail: transmute` is unsafe and requires unsafe block
#![forbid(unsafe_code)]
amiga::chip! {
    static DATA: [u8; 4] = core::mem::transmute::<u32, [u8; 4]>(1);
}

fn main() {}
