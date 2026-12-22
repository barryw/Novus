#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Exec, Miggy1200RtgStatus};
    let Ok(exec) = Exec::attach() else { return 20; };
    let Some(card) = Miggy1200RtgStatus::attach(&exec) else { return 20; };
    if card.show_indexed_bars(0x00ff_0000) { 0 } else { 20 }
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());
#[cfg(not(target_os = "amigaos"))]
fn main() {}
