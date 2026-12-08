//@ fail: duplicate method ID
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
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

    impl Stub {
        #[method(0x8550_0101)]
        fn one(&mut self) -> u32 {
            1
        }

        #[method(0x8550_0101)]
        fn two(&mut self) -> u32 {
            2
        }
    }
}
