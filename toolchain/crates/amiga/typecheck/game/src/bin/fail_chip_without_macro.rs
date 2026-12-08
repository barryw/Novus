//@ fail: is unsafe and requires unsafe
static DATA: amiga::Chip<[u16; 4]> = amiga::Chip::__new([0; 4]);

fn main() {}
