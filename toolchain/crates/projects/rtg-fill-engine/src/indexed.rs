#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Exec, Miggy1200RtgStatus, RtgFillError};
    let Ok(exec) = Exec::attach() else { return 20; };
    let Some(card) = Miggy1200RtgStatus::attach(&exec) else { return 20; };
    match card.test_indexed_fill() {
        Ok(()) => 0,
        Err(RtgFillError::Card) => 20,
        Err(_) => 5,
    }
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());
#[cfg(not(target_os = "amigaos"))]
fn main() {}
