//@ fail: cannot be sent between threads safely
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub {
        cache: core::cell::Cell<*mut u8>,
    }

    impl Class for Stub {
        fn new() -> Option<Self> { None }
    }
}
