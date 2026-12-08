//@ fail: the trait bound `u32: amiga::class::prelude::Message` is not satisfied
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
        fn add(&mut self, amount: &u32) -> u32 {
            *amount
        }
    }
}
