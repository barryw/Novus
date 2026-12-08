//! Cold-start ROM resident that installs an Exec resource.
#![no_std]

use amiga_core::resident::RomHooks;

struct Example;

impl RomHooks for Example {
    // Optional example: initialize resource data before publication.
    // Remove /* and */ to enable.
    /*
    fn initialize(resource: &mut amiga_core::resident::RomResource) -> bool {
        // Put permanent state in Exec-allocated RAM, never in writable ROM.
        resource.value = 0x1234_5678;
        true
    }
    */
}

amiga_core::export_rom_resource!(Example);
