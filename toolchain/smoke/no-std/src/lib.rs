#![no_std]
#![feature(f128)]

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

#[unsafe(no_mangle)]
pub extern "C" fn novus_mul64(a: u64, b: u64) -> u64 {
    a.wrapping_mul(b)
}

#[unsafe(no_mangle)]
pub extern "C" fn novus_squareq(value: f128) -> f128 {
    value * value
}

unsafe extern "C" {
    fn c_squareq(value: f128) -> f128;
}

#[unsafe(no_mangle)]
pub extern "C" fn novus_check_c_f128() -> u32 {
    let one = 1.0f128;
    let precise = f128::from_bits(one.to_bits() + (1u128 << 12));
    let expected = f128::from_bits(one.to_bits() + (1u128 << 13));
    u32::from(unsafe { c_squareq(precise) } != expected)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
