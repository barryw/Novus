//! dmawatch SECONDS FILE: which of Paula's four audio channels has its DMA
//! on, read from DMACONR fifty times a second for SECONDS, written to FILE
//! as each change and the time since the start. Shows when a program's
//! sounds start and stop on the hardware itself: start it with `Run`, then
//! the program. The Miggy1200's chipset reads these bits as clear while
//! Paula plays; FS-UAE's reports them.

use amiga_sys::Dos;
use std::fmt::Write as _;

/// DMACONR: reading it changes nothing.
const DMACONR: usize = 0xdff002;
/// DMAEN and AUD0EN to AUD3EN.
const AUDIO: u16 = 0x020f;

fn ticks(date: &amiga_sys::types::DateStamp) -> i64 {
    (date.ds_Days as i64 * 1440 + date.ds_Minute as i64) * 3000 + date.ds_Tick as i64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(seconds), Some(path)) = (args.first().and_then(|s| s.parse::<i64>().ok()), args.get(1)) else {
        eprintln!("usage: dmawatch SECONDS FILE");
        std::process::exit(20);
    };
    let dos = Dos::open(37).expect("dos");
    let mut changes: Vec<(i64, u16)> = Vec::with_capacity(4096);
    let start = ticks(&dos.DateStamp());
    let mut last = u16::MAX;
    loop {
        let now = ticks(&dos.DateStamp()) - start;
        // SAFETY: DMACONR is a read-only custom chip register; reading it
        // has no effect.
        let bits = unsafe { std::ptr::read_volatile(DMACONR as *const u16) } & AUDIO;
        if bits != last && changes.len() < changes.capacity() {
            changes.push((now, bits));
            last = bits;
        }
        if now >= seconds * 50 {
            break;
        }
        dos.Delay(1);
    }
    let mut out = String::new();
    for (at, bits) in changes {
        let _ = write!(out, "{:3}.{:02} s DMA {}", at / 50, at % 50 * 2, if bits & 0x200 != 0 { "on " } else { "off" });
        for channel in 0..4 {
            if bits & 1 << channel != 0 {
                let _ = write!(out, " audio {channel}");
            }
        }
        out.push('\n');
    }
    std::fs::write(path, out).expect("write");
}
