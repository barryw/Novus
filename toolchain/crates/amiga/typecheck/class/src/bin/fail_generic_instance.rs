//@ fail: instance data must be 'static: remove its lifetime and type parameters
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub<'a> {
        name: &'a str,
    }

    impl Class for Stub<'static> {
        fn new() -> Option<Self> { Some(Stub { name: "" }) }
    }
}
