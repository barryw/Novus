//@ fail: instance data is too large: MakeClass takes at most 65535 bytes
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub {
        buffer: [u8; 65536],
    }

    impl Class for Stub {
        fn new() -> Option<Self> { None }
    }
}
