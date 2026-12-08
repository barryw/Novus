//@ fail: a #[method] handler is a safe fn(&mut self) or fn(&mut self, message: &Message) returning a value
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

    #[message]
    pub struct Add {
        pub amount: u32,
    }

    impl Stub {
        #[method(0x8550_0101)]
        fn add(&mut self, message: Add) -> u32 {
            message.amount
        }
    }
}
