//@ fail: not an ILBM picture: the FORM is `PBM `
use amiga::game::{Picture, include_ilbm};

static P: Picture = include_ilbm!("../../fixtures/pbm.iff");

fn main() {}
