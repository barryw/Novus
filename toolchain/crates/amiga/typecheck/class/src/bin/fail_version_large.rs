//@ fail: version must be at most 255
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 256, revision = 0, superclass = "imageclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub {
        #[attr(0x8550_0001, isg)]
        pen: u8,
    }

    impl Class for Stub {
        fn new() -> Option<Self> { Some(Stub { pen: 1 }) }
    }
}
