#![forbid(unsafe_code)]

use amiga_library_macros::amiga_device;

#[amiga_device(name = "example.device", version = 1, revision = 0)]
mod example {
    #[command(1)]
    pub fn reset() -> i8 { 0 }

    #[command(2)]
    pub fn read() -> i8 { -3 }
}

#[test]
fn safe_commands_and_manifest() {
    let _: extern "C" fn(u16) -> i8 = __NOVUS_DEVICE_DISPATCH;
    assert_eq!(__NOVUS_DEVICE_DISPATCH(1), 0);
    assert_eq!(__NOVUS_DEVICE_DISPATCH(2), -3);
    assert_eq!(__NOVUS_DEVICE_DISPATCH(99), -3);
    assert_eq!(&__NOVUS_DEVICE_NAME, b"example.device\0");
    assert_eq!(__NOVUS_DEVICE_VERSION, 1);
    assert_eq!(__NOVUS_DEVICE_REVISION, 0);
    assert_eq!(__NOVUS_DEVICE_ABI_VERSION, 1);
}
