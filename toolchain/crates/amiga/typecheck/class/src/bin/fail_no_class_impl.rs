//@ fail: Class` is not implemented for `Stub`
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
mod stub {
    #[instance]
    pub struct Stub {
        pen: u8,
    }
}
