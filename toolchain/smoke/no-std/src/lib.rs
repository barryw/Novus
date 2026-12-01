#![no_std]

#[unsafe(no_mangle)]
pub extern "C" fn novus_smoke_main(value: u32) -> u32 {
    value.swap_bytes()
}

#[unsafe(no_mangle)]
pub extern "C" fn novus_rotate_left(value: u32) -> u32 {
    value.rotate_left(16)
}

#[unsafe(no_mangle)]
pub extern "C" fn novus_rotate_right(value: u32) -> u32 {
    value.rotate_right(16)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
