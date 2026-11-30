#![no_std]

#[unsafe(no_mangle)]
pub extern "C" fn novus_smoke_main() -> u32 {
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
