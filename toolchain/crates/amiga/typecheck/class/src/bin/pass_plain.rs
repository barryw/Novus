//@ pass
#![no_std]
#![no_main]
#![forbid(unsafe_code)]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.class", version = 1, revision = 0, superclass = "modelclass", public)]
mod model {
    use super::*;

    #[instance]
    pub struct Model {
        #[attr(0x8552_0001, isgu)]
        level: u32,
    }

    impl Class for Model {
        fn new() -> Option<Self> {
            None
        }
    }

    impl Model {
        #[method(0x8552_0101)]
        fn level(&mut self) -> u32 {
            self.level
        }
    }
}
