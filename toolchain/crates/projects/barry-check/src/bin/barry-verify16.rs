#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

#[cfg(target_os = "amigaos")]
amiga::compact_main!(barry_check::run::<16, false>());

#[cfg(not(target_os = "amigaos"))]
fn main() {}
