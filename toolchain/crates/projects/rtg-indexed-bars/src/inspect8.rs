#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Exec, Miggy1200RtgStatus};
    let Ok(exec) = Exec::attach() else { return 20; };
    let Some(card) = Miggy1200RtgStatus::attach(&exec) else { return 20; };
    card.inspect_indexed_status().map(i32::from).unwrap_or(20)
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());
#[cfg(not(target_os = "amigaos"))]
fn main() {}
