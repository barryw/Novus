//@ fail: too many planes: 24
use amiga::game::{Picture, include_ilbm};

static P: Picture = include_ilbm!("../../fixtures/deep.iff");

fn main() {}
