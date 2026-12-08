//@ fail: cannot read
use amiga::game::{Picture, include_ilbm};

static P: Picture = include_ilbm!("../../fixtures/missing.iff");

fn main() {}
