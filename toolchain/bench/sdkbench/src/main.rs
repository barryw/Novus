//! Crates the Amiga SDK may build on, each beside the hand-written code it
//! stands in for. A crate row slower than its "by hand" row is abstraction
//! cost that the compiler did not remove. Each line: name, work, ms, checksum.

use std::hint::black_box;
use std::time::Instant;

fn bench(name: &str, work: &str, run: impl FnOnce() -> u32) {
    let only = std::env::args().nth(1);
    if only.as_deref().is_some_and(|chosen| !name.starts_with(chosen)) {
        return;
    }
    let start = Instant::now();
    let sum = run();
    let millis = start.elapsed().as_millis();
    println!("{name:<26} {work:<34} {millis:>7} ms  [{sum:08x}]");
}

struct Xs(u32);
impl Xs {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

fn data(len: usize, seed: u32) -> Vec<u8> {
    let mut x = Xs(seed);
    (0..len).map(|_| x.next() as u8).collect()
}

/// Bytes that compress: words from a small vocabulary.
fn text(len: usize) -> Vec<u8> {
    const WORDS: [&str; 8] = ["window ", "screen ", "gadget ", "bitmap ", "library ", "device ", "task ", "port "];
    let mut x = Xs(7);
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        out.extend_from_slice(WORDS[(x.next() & 7) as usize].as_bytes());
    }
    out.truncate(len);
    out
}

mod flags {
    use super::*;
    bitflags::bitflags! {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub struct Idcmp: u32 {
            const SIZE_VERIFY = 1 << 0;
            const NEW_SIZE = 1 << 1;
            const REFRESH = 1 << 2;
            const MOUSE_BUTTONS = 1 << 3;
            const MOUSE_MOVE = 1 << 4;
            const GADGET_DOWN = 1 << 5;
            const GADGET_UP = 1 << 6;
            const CLOSE_WINDOW = 1 << 9;
            const RAW_KEY = 1 << 10;
            const VANILLA_KEY = 1 << 21;
            const INTUI_TICKS = 1 << 22;
        }
    }
    pub fn run() {
        const N: u32 = 200_000;
        bench("bitflags ops", "200k insert/contains/remove", || {
            let (mut x, mut flags, mut hits) = (Xs(1), Idcmp::empty(), 0u32);
            for _ in 0..N {
                let event = Idcmp::from_bits_truncate(black_box(x.next()));
                flags.insert(event & (Idcmp::MOUSE_BUTTONS | Idcmp::RAW_KEY | Idcmp::CLOSE_WINDOW));
                if flags.contains(Idcmp::CLOSE_WINDOW | Idcmp::RAW_KEY) { hits += 1; flags.remove(Idcmp::RAW_KEY); }
                if event.intersects(Idcmp::GADGET_UP | Idcmp::GADGET_DOWN) { flags.toggle(Idcmp::REFRESH); }
            }
            hits ^ flags.bits()
        });
        bench("bitflags by hand", "200k same, u32 masks", || {
            const ALL: u32 = 0x60067f;
            let (mut x, mut flags, mut hits) = (Xs(1), 0u32, 0u32);
            for _ in 0..N {
                let event = black_box(x.next()) & ALL;
                flags |= event & (1 << 3 | 1 << 10 | 1 << 9);
                if flags & (1 << 9 | 1 << 10) == (1 << 9 | 1 << 10) { hits += 1; flags &= !(1 << 10); }
                if event & (1 << 6 | 1 << 5) != 0 { flags ^= 1 << 2; }
            }
            hits ^ flags
        });
    }
}

mod bytes {
    use super::*;
    use byteorder::{BigEndian, ByteOrder, LittleEndian};
    use zerocopy::byteorder::big_endian::{U16, U32};
    use zerocopy::{FromBytes, Immutable, KnownLayout, Unaligned};

    /// An IFF-style chunk record: big-endian on disk, as on the Amiga.
    #[derive(FromBytes, KnownLayout, Immutable, Unaligned)]
    #[repr(C)]
    struct Record {
        id: U32,
        length: U32,
        kind: U16,
        flags: U16,
    }

    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Native {
        id: u32,
        length: u32,
        kind: u16,
        flags: u16,
    }

    pub fn run() {
        let buffer = data(12 * 4096, 3);
        const PASSES: u32 = 6;
        bench("zerocopy records", "6x 4096 BE records", || {
            let mut sum = 0u32;
            for _ in 0..PASSES {
                let records = <[Record]>::ref_from_bytes(black_box(&buffer[..])).unwrap();
                for record in records {
                    sum = sum.wrapping_add(record.id.get() ^ record.length.get()).wrapping_add((record.kind.get() ^ record.flags.get()) as u32);
                }
            }
            sum
        });
        bench("bytemuck records", "6x 4096 native records", || {
            let mut sum = 0u32;
            // Vec<u8> data is only byte-aligned as far as the type system knows.
            let aligned: Vec<u32> = buffer.chunks_exact(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect();
            for _ in 0..PASSES {
                let records: &[Native] = bytemuck::cast_slice(black_box(&aligned[..]));
                for record in records {
                    sum = sum.wrapping_add(record.id ^ record.length).wrapping_add((record.kind ^ record.flags) as u32);
                }
            }
            sum
        });
        bench("byteorder records", "6x 4096 BE records", || {
            let mut sum = 0u32;
            for _ in 0..PASSES {
                for record in black_box(&buffer[..]).chunks_exact(12) {
                    sum = sum.wrapping_add(BigEndian::read_u32(&record[0..4]) ^ BigEndian::read_u32(&record[4..8]))
                        .wrapping_add((BigEndian::read_u16(&record[8..10]) ^ BigEndian::read_u16(&record[10..12])) as u32);
                }
            }
            sum
        });
        bench("records by hand", "6x 4096 BE records", || {
            let mut sum = 0u32;
            for _ in 0..PASSES {
                for r in black_box(&buffer[..]).chunks_exact(12) {
                    sum = sum.wrapping_add(u32::from_be_bytes([r[0], r[1], r[2], r[3]]) ^ u32::from_be_bytes([r[4], r[5], r[6], r[7]]))
                        .wrapping_add((u16::from_be_bytes([r[8], r[9]]) ^ u16::from_be_bytes([r[10], r[11]])) as u32);
                }
            }
            sum
        });
        bench("byteorder LE u32", "6x 12288 LE words", || {
            let mut sum = 0u32;
            for _ in 0..PASSES {
                for word in black_box(&buffer[..]).chunks_exact(4) { sum = sum.wrapping_add(LittleEndian::read_u32(word)); }
            }
            sum
        });
    }
}

mod collections {
    use super::*;
    pub fn run() {
        const N: u32 = 10_000;
        bench("arrayvec push+sum", "10k x 16 push, sum", || {
            let mut sum = 0u32;
            for round in 0..N {
                let mut v = arrayvec::ArrayVec::<u32, 16>::new();
                for i in 0..16 { v.push(black_box(round ^ i)); }
                sum = sum.wrapping_add(v.iter().sum::<u32>());
            }
            sum
        });
        bench("heapless push+sum", "10k x 16 push, sum", || {
            let mut sum = 0u32;
            for round in 0..N {
                let mut v = heapless::Vec::<u32, 16>::new();
                for i in 0..16 { let _ = v.push(black_box(round ^ i)); }
                sum = sum.wrapping_add(v.iter().sum::<u32>());
            }
            sum
        });
        bench("tinyvec push+sum", "10k x 16 push, sum", || {
            let mut sum = 0u32;
            for round in 0..N {
                let mut v = tinyvec::ArrayVec::<[u32; 16]>::new();
                for i in 0..16 { v.push(black_box(round ^ i)); }
                sum = sum.wrapping_add(v.iter().sum::<u32>());
            }
            sum
        });
        bench("array by hand", "10k x 16 store, sum", || {
            let mut sum = 0u32;
            for round in 0..N {
                let (mut v, mut len) = ([0u32; 16], 0usize);
                for i in 0..16 { v[len] = black_box(round ^ i); len += 1; }
                sum = sum.wrapping_add(v[..len].iter().sum::<u32>());
            }
            sum
        });
        bench("std Vec push+sum", "10k x 16 push, sum", || {
            let mut sum = 0u32;
            for round in 0..N {
                let mut v = Vec::with_capacity(16);
                for i in 0..16 { v.push(black_box(round ^ i)); }
                sum = sum.wrapping_add(v.iter().sum::<u32>());
            }
            sum
        });
        bench("heapless String", "5k x 24-char build", || {
            use core::fmt::Write;
            let mut sum = 0u32;
            for round in 0..N / 2 {
                let mut s = heapless::String::<32>::new();
                let _ = s.push_str("gadget-");
                let _ = write!(s, "{}", black_box(round));
                sum = sum.wrapping_add(s.len() as u32 + s.as_bytes()[s.len() - 1] as u32);
            }
            sum
        });
    }
}

mod math {
    use super::*;
    use fixed::types::I16F16;
    pub fn run() {
        const N: u32 = 50_000;
        bench("fixed I16F16 mul+add", "50k steps", || {
            let (mut value, step) = (I16F16::from_num(1), I16F16::from_bits(black_box(0x1_0100)));
            let mut sum = 0u32;
            for _ in 0..N {
                value = value.wrapping_mul(step).wrapping_add(I16F16::from_bits(0x333));
                if value > I16F16::from_num(1000) { value = I16F16::from_num(1); }
                sum = sum.wrapping_add(value.to_bits() as u32);
            }
            sum
        });
        bench("16.16 by hand", "50k steps", || {
            let (mut value, step) = (1i32 << 16, black_box(0x1_0100i32));
            let mut sum = 0u32;
            for _ in 0..N {
                value = ((value as i64 * step as i64) >> 16) as i32;
                value = value.wrapping_add(0x333);
                if value > 1000 << 16 { value = 1 << 16; }
                sum = sum.wrapping_add(value as u32);
            }
            sum
        });
        bench("fixed I16F16 div", "20k divides", || {
            let mut sum = 0u32;
            let mut x = Xs(5);
            for _ in 0..20_000 {
                let a = I16F16::from_bits((x.next() >> 4) as i32);
                let b = I16F16::from_bits((x.next() >> 12) as i32 | 0x100);
                sum = sum.wrapping_add(a.wrapping_div(b).to_bits() as u32);
            }
            sum
        });
        bench("i32 div", "20k divides", || {
            // The same operands as the I16F16 divide: what a divide costs
            // when it stays in 32 bits (divs.l).
            let mut sum = 0u32;
            let mut x = Xs(5);
            for _ in 0..20_000 {
                let a = (x.next() >> 4) as i32;
                let b = (x.next() >> 12) as i32 | 0x100;
                sum = sum.wrapping_add((a / b) as u32);
            }
            sum
        });
        bench("amiga sin", "20k lookups, Angle to Fixed", || {
            use amiga::math::{Angle, sin};
            let mut sum = 0u32;
            for round in 0..20_000u32 {
                let angle = Angle(black_box(round.wrapping_mul(2_617)) as u16);
                sum = sum.wrapping_add(sin(angle).to_bits() as u32);
            }
            sum
        });
        bench("amiga atan2", "20k, Fixed to Angle", || {
            use amiga::math::{Fixed, atan2};
            let mut sum = 0u32;
            let mut x = Xs(9);
            for _ in 0..20_000 {
                let (y, x) = (Fixed::from_bits(x.next() as i32), Fixed::from_bits(x.next() as i32));
                sum = sum.wrapping_add(u32::from(atan2(y, x).0));
            }
            sum
        });
        bench("fixed sqrt", "20k, I16F16", || {
            let mut sum = 0u32;
            let mut x = Xs(11);
            for _ in 0..20_000 {
                let value = I16F16::from_bits((x.next() >> 1) as i32);
                sum = sum.wrapping_add(value.sqrt().to_bits() as u32);
            }
            sum
        });
        bench("libm sinf+sqrtf", "2k each, soft float", || {
            let mut sum = 0u32;
            for i in 0..2_000u32 {
                let x = black_box(i as f32 * 0.001);
                sum = sum.wrapping_add((libm::sinf(x) * 1000.0) as i32 as u32).wrapping_add((libm::sqrtf(x) * 1000.0) as u32);
            }
            sum
        });
        bench("micromath sin+sqrt", "2k each, approximations", || {
            use micromath::F32Ext;
            let mut sum = 0u32;
            for i in 0..2_000u32 {
                let x = black_box(i as f32 * 0.001);
                sum = sum.wrapping_add((F32Ext::sin(x) * 1000.0) as i32 as u32).wrapping_add((F32Ext::sqrt(x) * 1000.0) as u32);
            }
            sum
        });
        bench("std f32 sin+sqrt", "2k each", || {
            let mut sum = 0u32;
            for i in 0..2_000u32 {
                let x = black_box(i as f32 * 0.001);
                sum = sum.wrapping_add((x.sin() * 1000.0) as i32 as u32).wrapping_add((x.sqrt() * 1000.0) as u32);
            }
            sum
        });
        bench("fixed sin table", "2k lookups, 16.16", || {
            // What a no-FPU program does instead: a quarter-wave table.
            let table: Vec<i32> = (0..=256).map(|i| (libm::sin(i as f64 * core::f64::consts::FRAC_PI_2 / 256.0) * 65536.0) as i32).collect();
            let mut sum = 0u32;
            for round in 0..2_000u32 {
                let angle = black_box(round.wrapping_mul(53)) & 1023;
                let (quadrant, index) = (angle >> 8, (angle & 255) as usize);
                let value = match quadrant { 0 => table[index], 1 => table[256 - index], 2 => -table[index], _ => -table[256 - index] };
                sum = sum.wrapping_add(value as u32);
            }
            sum
        });
    }
}

mod codecs {
    use super::*;
    pub fn run() {
        let words = text(16 * 1024);
        let noise = data(64 * 1024, 9);
        bench("miniz deflate level 6", "16 KiB text", || {
            let packed = miniz_oxide::deflate::compress_to_vec(black_box(&words), 6);
            packed.len() as u32 ^ (packed[packed.len() / 2] as u32) << 24
        });
        let packed = miniz_oxide::deflate::compress_to_vec(&words, 6);
        bench("miniz inflate", "10x 16 KiB text", || {
            let mut sum = 0u32;
            for _ in 0..10 {
                let out = miniz_oxide::inflate::decompress_to_vec(black_box(&packed)).unwrap();
                sum = sum.wrapping_add(out.len() as u32 + out[1000] as u32);
            }
            sum
        });
        bench("lz4_flex compress", "4x 16 KiB text", || {
            let mut sum = 0u32;
            for _ in 0..4 { sum = sum.wrapping_add(lz4_flex::compress(black_box(&words)).len() as u32); }
            sum
        });
        let lz = lz4_flex::compress(&words);
        bench("lz4_flex decompress", "20x 16 KiB text", || {
            let mut sum = 0u32;
            for _ in 0..20 {
                let out = lz4_flex::decompress(black_box(&lz), words.len()).unwrap();
                sum = sum.wrapping_add(out.len() as u32 + out[1000] as u32);
            }
            sum
        });
        bench("crc32fast", "2x 64 KiB", || {
            let mut sum = 0u32;
            for _ in 0..2 { sum = sum.wrapping_add(crc32fast::hash(black_box(&noise))); }
            sum
        });
        bench("crc32 by hand", "2x 64 KiB, bytewise table", || {
            let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 })).collect();
            let mut sum = 0u32;
            for _ in 0..2 {
                let mut crc = !0u32;
                for &byte in black_box(&noise[..]) { crc = table[((crc ^ byte as u32) & 0xff) as usize] ^ crc >> 8; }
                sum = sum.wrapping_add(!crc);
            }
            sum
        });
        bench("sha2 SHA-256", "16 KiB", || {
            use sha2::Digest;
            let digest = sha2::Sha256::digest(black_box(&noise[..16384]));
            u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
        });
        bench("md-5", "64 KiB", || {
            use md5::Digest;
            let mut sum = 0u32;
            for _ in 0..1 {
                let digest = md5::Md5::digest(black_box(&noise));
                sum ^= u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
            }
            sum
        });
    }
}

mod parsing {
    use super::*;
    fn lines() -> String {
        let mut x = Xs(11);
        let mut out = String::new();
        for i in 0..1000 { out.push_str(&format!("key{}={}\n", i, x.next() % 100_000)); }
        out
    }
    pub fn run() {
        let input = lines();
        bench("winnow key=value", "1000 lines", || {
            use winnow::Parser;
            use winnow::ascii::{alphanumeric1, dec_uint, line_ending};
            use winnow::combinator::{separated_pair, terminated};
            let mut sum = 0u32;
            for _ in 0..1 {
                let mut rest = black_box(input.as_str());
                while !rest.is_empty() {
                    let (key, value): (&str, u32) = terminated(separated_pair(alphanumeric1::<_, winnow::error::ContextError>, '=', dec_uint), line_ending).parse_next(&mut rest).unwrap();
                    sum = sum.wrapping_add(value).wrapping_add(key.len() as u32);
                }
            }
            sum
        });
        bench("nom key=value", "1000 lines", || {
            use nom::Parser;
            use nom::character::complete::{alphanumeric1, char, line_ending, u32 as number};
            use nom::sequence::{separated_pair, terminated};
            let mut sum = 0u32;
            for _ in 0..1 {
                let mut rest = black_box(input.as_str());
                while !rest.is_empty() {
                    let (next, (key, value)) = terminated(separated_pair(alphanumeric1::<&str, nom::error::Error<&str>>, char('='), number), line_ending).parse(rest).unwrap();
                    rest = next;
                    sum = sum.wrapping_add(value).wrapping_add(key.len() as u32);
                }
            }
            sum
        });
        bench("key=value by hand", "1000 lines", || {
            let mut sum = 0u32;
            for _ in 0..1 {
                for line in black_box(input.as_str()).lines() {
                    let (key, value) = line.split_once('=').unwrap();
                    sum = sum.wrapping_add(value.parse::<u32>().unwrap()).wrapping_add(key.len() as u32);
                }
            }
            sum
        });
        let request = b"GET /devs/monitors/index.html HTTP/1.1\r\nHost: amiga.local\r\nUser-Agent: sdkbench/0.1\r\nAccept: text/html,application/xhtml+xml\r\nAccept-Language: en\r\nConnection: keep-alive\r\nCookie: session=0123456789abcdef\r\n\r\n";
        bench("httparse request", "1k requests, 6 headers", || {
            let mut sum = 0u32;
            for _ in 0..1_000 {
                let mut headers = [httparse::EMPTY_HEADER; 16];
                let mut parsed = httparse::Request::new(&mut headers);
                let status = parsed.parse(black_box(&request[..])).unwrap();
                sum = sum.wrapping_add(status.unwrap() as u32 + parsed.headers.len() as u32 + parsed.path.unwrap().len() as u32);
            }
            sum
        });
        #[derive(serde::Serialize, serde::Deserialize)]
        struct Prefs { width: u16, height: u16, depth: u8, title: String, palette: Vec<u32>, interlace: bool }
        bench("postcard round trip", "500 structs, 16-entry palette", || {
            let prefs = Prefs { width: 640, height: 512, depth: 8, title: "Workbench Screen".into(), palette: (0..16).map(|i| i * 0x11_1111).collect(), interlace: true };
            let mut sum = 0u32;
            for _ in 0..500 {
                let wire = postcard::to_allocvec(black_box(&prefs)).unwrap();
                let back: Prefs = postcard::from_bytes(&wire).unwrap();
                sum = sum.wrapping_add(wire.len() as u32 + back.palette[15] + back.width as u32 + back.title.len() as u32 + back.depth as u32 + back.height as u32 + back.interlace as u32);
            }
            sum
        });
    }
}

mod misc {
    use super::*;
    pub fn run() {
        const N: u32 = 100_000;
        bench("portable-atomic u64", "100k fetch_add", || {
            let counter = portable_atomic::AtomicU64::new(0);
            for i in 0..N { counter.fetch_add(black_box(i as u64) << 8, portable_atomic::Ordering::Relaxed); }
            let total = counter.load(portable_atomic::Ordering::Relaxed);
            (total >> 32) as u32 ^ total as u32
        });
        bench("std AtomicU32", "100k fetch_add", || {
            let counter = std::sync::atomic::AtomicU32::new(0);
            for i in 0..N { counter.fetch_add(black_box(i), std::sync::atomic::Ordering::Relaxed); }
            counter.load(std::sync::atomic::Ordering::Relaxed)
        });
        bench("fastrand u32", "100k values", || {
            let mut rng = fastrand::Rng::with_seed(7);
            (0..N).fold(0u32, |sum, _| sum.wrapping_add(rng.u32(..)))
        });
        bench("oorandom Rand32", "100k values", || {
            let mut rng = oorandom::Rand32::new(7);
            (0..N).fold(0u32, |sum, _| sum.wrapping_add(rng.rand_u32()))
        });
        bench("xorshift32 by hand", "100k values", || {
            let mut rng = Xs(7);
            (0..N).fold(0u32, |sum, _| sum.wrapping_add(rng.next()))
        });
        bench("log disabled", "100k debug! calls, no logger", || {
            let mut sum = 0u32;
            for i in 0..N { log::debug!("value {}", black_box(i)); sum = sum.wrapping_add(i); }
            sum
        });
    }
}

fn main() {
    flags::run();
    bytes::run();
    collections::run();
    math::run();
    // miniz_oxide keeps about 70 KiB of compressor state on the stack; the main
    // thread has 64 KiB.
    std::thread::Builder::new().stack_size(256 * 1024).spawn(codecs::run).unwrap().join().unwrap();
    parsing::run();
    misc::run();
}
