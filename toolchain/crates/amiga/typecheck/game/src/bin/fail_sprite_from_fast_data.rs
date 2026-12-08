//@ fail: expected `&Chip<[[u16; 2]]>`
static DATA: [[u16; 2]; 3] = [[0; 2]; 3];
static S: amiga::game::Sprite = amiga::game::Sprite::__new(&DATA);

fn main() {}
