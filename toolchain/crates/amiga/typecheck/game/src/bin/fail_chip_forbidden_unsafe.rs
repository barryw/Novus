//@ fail: usage of an `unsafe` block
#![forbid(unsafe_code)]
static DATA: amiga::Chip<[u16; 4]> = unsafe { amiga::Chip::__new([0; 4]) };

fn main() {}
