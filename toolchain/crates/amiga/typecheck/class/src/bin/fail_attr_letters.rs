//@ fail: applicability is letters from i (OM_NEW), s (OM_SET), g (OM_GET), u (OM_UPDATE), each once
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub {
        #[attr(0x8550_0001, isx)]
        pen: u8,
    }

    impl Class for Stub {
        fn new() -> Option<Self> { Some(Stub { pen: 1 }) }
    }
}
