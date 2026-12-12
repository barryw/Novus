//! Cold-start ROM resident that installs an Exec resource.
#![no_std]
#![forbid(unsafe_code)]

use amiga_core::resident::{RomHooks, RomResource};

struct Example;

impl RomHooks for Example {
    fn initialize(resource: &mut RomResource) -> bool {
        // Test hook for romprobe's `panic` mode: while a public port named
        // rom-stub.panic exists, initialization panics, which must reject
        // the resident and free its resource. Delete it in a real resident.
        if amiga_core::public_port_exists(c"rom-stub.panic") {
            panic!("rom-stub test panic");
        }
        // Optional: initialize resource data before publication. Put
        // permanent state in Exec-allocated RAM, never in writable ROM.
        // resource.value = 0x1234_5678;
        let _ = resource;
        true
    }
}

amiga_core::export_rom_resource!(Example);
