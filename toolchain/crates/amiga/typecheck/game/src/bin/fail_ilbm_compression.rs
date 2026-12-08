//@ fail: unsupported compression method 2
use amiga::game::{Picture, include_ilbm};

static P: Picture = include_ilbm!("../../fixtures/packed2.iff");

fn main() {}
