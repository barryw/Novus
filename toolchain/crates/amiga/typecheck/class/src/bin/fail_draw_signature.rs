//@ fail: method `draw` has an incompatible type for trait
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

    impl Image for Stub {
        fn draw(&mut self, draw: &mut Draw<'_>) -> u32 {
            draw.forward()
        }
    }
}
