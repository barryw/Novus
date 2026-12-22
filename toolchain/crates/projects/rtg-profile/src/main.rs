#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

use core::fmt::{self, Write};

const NAMES: [&str; 14] = [
    "fill_calls", "fill_hw", "copy_calls", "copy_hw", "template_cpu",
    "planar_chunky_cpu", "planar_direct_cpu", "pattern_cpu", "line_cpu",
    "invert_cpu", "wait_calls", "template_hw", "invert_hw", "barry_rejects",
];

fn report(out: &mut impl Write, words: &[u32; 32], revision: u16) -> fmt::Result {
    if revision == 107 || revision == 109 {
        writeln!(out, "PLANAR_COUNTERS unavailable; use API trace and CPU write watch")?;
    }
    writeln!(out, "BARRY_PROFILE abi={} size=128", words[1] >> 16)?;
    for (index, name) in NAMES.iter().enumerate() {
        writeln!(out, "{name}={}", words[index + 2])?;
    }
    writeln!(out, "fill_cpu={} copy_cpu={}",
        words[2].wrapping_sub(words[3]), words[4].wrapping_sub(words[5]))?;
    writeln!(out, "LAST_TEMPLATE fmt={} mask={:02x} width={} height={}",
        words[16] >> 16, words[16] & 255, words[17] >> 16, words[17] & 65535)?;
    writeln!(out, "LAST_P2C minterm={:02x} mask={:02x} width={} height={}",
        (words[20] >> 16) & 255, words[20] & 255, words[23] >> 16, words[23] & 65535)?;
    writeln!(out, "LAST_P2D minterm={:02x} mask={:02x} width={} height={}",
        (words[26] >> 16) & 255, words[26] & 255, words[29] >> 16, words[29] & 65535)?;
    writeln!(out, "PASS_BARRY_PROFILE")
}

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Dos, miggy_profile::Profile};
    let Some(dos) = Dos::open(37) else { return 20; };
    let mut out = dos.stdout();
    let Ok(profile) = Profile::open() else {
        let _ = writeln!(out, "No compatible Miggy1200 drawing diagnostic is active.");
        return 5;
    };
    let (_, revision) = profile.version_revision();
    let Ok(snapshot) = profile.snapshot() else { return 5; };
    drop(profile);
    if report(&mut out, &snapshot.words, revision).is_err() { 20 } else { 0 }
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());

#[cfg(not(target_os = "amigaos"))]
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_keeps_c_output_contract() {
        let mut words = [0; 32];
        words[1] = 0x0002_0080;
        words[2] = 8;
        words[3] = 3;
        let mut output = std::string::String::new();
        report(&mut output, &words, 109).unwrap();
        assert!(output.starts_with("PLANAR_COUNTERS unavailable; use API trace and CPU write watch\nBARRY_PROFILE abi=2 size=128\nfill_calls=8\nfill_hw=3\n"));
        assert!(output.contains("fill_cpu=5 copy_cpu=0\n"));
        assert!(output.ends_with("PASS_BARRY_PROFILE\n"));
    }
}
