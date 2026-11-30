use std::fs::File;
use std::io::Read;

fn main() -> std::io::Result<()> {
    let path = std::env::args_os().nth(1).ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut file = File::open(path)?;
    let mut buffer = [0u8; 4096];
    let mut first = [0u8; 8];
    let mut size = 0usize;
    let mut hash = 0xcbf29ce484222325u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        if size == 0 {
            let prefix = count.min(first.len());
            first[..prefix].copy_from_slice(&buffer[..prefix]);
        }
        for &byte in &buffer[..count] {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        size += count;
    }
    println!("size={size} fnv={hash:016x} first={first:02x?}");
    Ok(())
}
