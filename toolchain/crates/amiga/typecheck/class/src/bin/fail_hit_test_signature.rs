//@ fail: method `hit_test` has an incompatible type for trait
#![no_std]
#![no_main]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.gadget", version = 1, revision = 0, superclass = "gadgetclass")]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub;

    impl Class for Stub {
        fn new() -> Option<Self> { Some(Stub) }
    }

    impl Gadget for Stub {
        fn hit_test(&mut self, _hit: &mut HitTest<'_>) -> u32 { 4 }
    }
}
