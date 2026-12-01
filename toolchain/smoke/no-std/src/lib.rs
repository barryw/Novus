#![no_std]

#[unsafe(no_mangle)]
pub extern "C" fn novus_smoke_main() -> u32 {
    (core::hint::black_box(0x1234_5678_u32).swap_bytes() != 0x7856_3412) as u32
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
