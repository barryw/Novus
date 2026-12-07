#![feature(asm_experimental_arch)]
//! Timings of common crates on 68k AmigaOS. Each line: name, work done, milliseconds.
//! Every workload folds its result into a checksum so the optimizer cannot drop it.

use std::hint::black_box;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

/// `cratebench <group> <first> <count>` runs only benchmarks `first..first + count` of a
/// group, so one screen of a small Shell window holds the output.
static INDEX: AtomicU32 = AtomicU32::new(0);

fn bench(name: &str, work: &str, run: impl FnOnce() -> u32) {
    let index = INDEX.fetch_add(1, Ordering::Relaxed);
    let argument = |position| std::env::args().nth(position).and_then(|text| text.parse::<u32>().ok());
    let first = argument(2).unwrap_or(0);
    if index < first || index - first >= argument(3).unwrap_or(u32::MAX) {
        return;
    }
    let start = Instant::now();
    let sum = run();
    let millis = start.elapsed().as_millis();
    if std::env::args().len() > 2 {
        println!("{name:<26}{millis:>7} ms {sum:08x}");
    } else {
        println!("{name:<26} {work:<34} {millis:>7} ms  [{sum:08x}]");
    }
}

/// xorshift32: fixed input data, the same on every machine.
struct Xs(u32);
impl Xs {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[cfg(feature = "hash")]
mod hash {
    use super::*;
    use std::collections::{BTreeMap, HashMap};
    use std::hash::{BuildHasherDefault, Hasher};

    /// One 32-bit multiply per word: the kind of hasher that suits a 32-bit CPU.
    #[derive(Default)]
    pub struct Mul32(u32);
    impl Hasher for Mul32 {
        fn finish(&self) -> u64 { u64::from(self.0) << 32 | u64::from(self.0) }
        fn write(&mut self, bytes: &[u8]) {
            for &byte in bytes { self.write_u32(u32::from(byte)); }
        }
        fn write_u32(&mut self, value: u32) { self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9e37_79b9); }
        fn write_usize(&mut self, value: usize) { self.write_u32(value as u32); }
    }

    pub fn run() {
        const N: u32 = 10_000;
        let keys: Vec<u32> = { let mut x = Xs(1); (0..N).map(|_| x.next()).collect() };
        let words: Vec<String> = keys.iter().map(|key| format!("key-{key:08x}")).collect();
        bench("HashMap<u32> SipHash", "10k insert + 10k get", || {
            let mut map = HashMap::new();
            for &key in &keys { map.insert(key, key); }
            keys.iter().fold(0, |sum, key| sum ^ map[key])
        });
        bench("HashMap<u32> mul32", "10k insert + 10k get", || {
            let mut map = HashMap::with_hasher(BuildHasherDefault::<Mul32>::default());
            for &key in &keys { map.insert(key, key); }
            keys.iter().fold(0, |sum, key| sum ^ map[key])
        });
        bench("hashbrown<u32> default", "10k insert + 10k get", || {
            let mut map = hashbrown::HashMap::new();
            for &key in &keys { map.insert(key, key); }
            keys.iter().fold(0, |sum, key| sum ^ map[key])
        });
        bench("BTreeMap<u32>", "10k insert + 10k get", || {
            let mut map = BTreeMap::new();
            for &key in &keys { map.insert(key, key); }
            keys.iter().fold(0, |sum, key| sum ^ map[key])
        });
        bench("HashMap<String> SipHash", "10k insert + 10k get", || {
            let mut map = HashMap::new();
            for (word, &key) in words.iter().zip(&keys) { map.insert(word.as_str(), key); }
            words.iter().fold(0, |sum, word| sum ^ map[word.as_str()])
        });
        bench("HashMap<String> mul32", "10k insert + 10k get", || {
            let mut map = HashMap::with_hasher(BuildHasherDefault::<Mul32>::default());
            for (word, &key) in words.iter().zip(&keys) { map.insert(word.as_str(), key); }
            words.iter().fold(0, |sum, word| sum ^ map[word.as_str()])
        });
        bench("sort_unstable u32", "10k values", || {
            let mut sorted = keys.clone();
            sorted.sort_unstable();
            sorted[N as usize / 2]
        });
    }
}

#[cfg(feature = "json")]
mod json {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct Item { id: u32, name: String, tags: Vec<String>, enabled: bool, price: f64 }

    pub fn run() {
        let mut x = Xs(2);
        let items: Vec<Item> = (0..100).map(|id| Item {
            id,
            name: format!("item-{:08x}", x.next()),
            tags: (0..3).map(|_| format!("t{}", x.next() % 100)).collect(),
            enabled: x.next() & 1 == 0,
            price: f64::from(x.next() % 100_000) / 100.0,
        }).collect();
        let text = serde_json::to_string(&items).unwrap();
        let work = format!("{} bytes, 100 records", text.len());
        bench("serde_json to_string", &work, || serde_json::to_string(black_box(&items)).unwrap().len() as u32);
        bench("serde_json from_str typed", &work, || {
            let parsed: Vec<Item> = serde_json::from_str(black_box(&text)).unwrap();
            parsed.iter().fold(0, |sum, item| sum ^ item.id ^ item.name.len() as u32)
        });
        bench("serde_json from_str Value", &work, || {
            let parsed: serde_json::Value = serde_json::from_str(black_box(&text)).unwrap();
            parsed.as_array().unwrap().len() as u32
        });
        let ints = serde_json::to_string(&(0..1000u32).map(|_| x.next()).collect::<Vec<_>>()).unwrap();
        bench("serde_json ints only", &format!("{} bytes, 1000 u32", ints.len()), || {
            let parsed: Vec<u32> = serde_json::from_str(black_box(&ints)).unwrap();
            parsed.iter().fold(0, |sum, value| sum ^ value)
        });
    }
}

#[cfg(any(feature = "re", feature = "relite"))]
mod re {
    use super::*;

    const PATTERN: &str = r"(\w+)@(\w+)\.(com|org|net)";

    pub fn text() -> String {
        let mut x = Xs(3);
        let mut text = String::new();
        while text.len() < 10_000 {
            let word = x.next();
            if word % 16 == 0 {
                text.push_str(&format!("user{}@host{}.org ", word % 1000, word % 77));
            } else {
                text.push_str(&format!("w{:x} ", word % 0xffff));
            }
        }
        text
    }

    pub fn run() {
        let text = text();
        let work = format!("{} bytes of text", text.len());
        bench("hand-written scan", &work, || {
            let mut count = 0;
            for (at, _) in text.match_indices('@') {
                let before = text[..at].bytes().rev().take_while(|byte| byte.is_ascii_alphanumeric()).count();
                let rest = &text[at + 1..];
                let host = rest.bytes().take_while(|byte| byte.is_ascii_alphanumeric()).count();
                let tail = &rest[host..];
                if before > 0 && host > 0 && [".com", ".org", ".net"].iter().any(|end| tail.starts_with(end)) {
                    count += 1;
                }
            }
            count
        });
        #[cfg(feature = "re")]
        {
            let mut compiled = None;
            bench("regex compile", PATTERN, || { compiled = Some(regex::Regex::new(black_box(PATTERN)).unwrap()); 0 });
            let compiled = compiled.unwrap_or_else(|| regex::Regex::new(PATTERN).unwrap());
            bench("regex find_iter", &work, || compiled.find_iter(black_box(&text)).count() as u32);
            bench("regex find_iter again", &work, || compiled.find_iter(black_box(&text)).count() as u32);
            bench("regex captures_iter", &work, || compiled.captures_iter(black_box(&text)).map(|c| c[2].len() as u32).sum());
            bench("regex is_match literal", &work, || {
                let literal = regex::Regex::new("no-such-literal").unwrap();
                u32::from(literal.is_match(black_box(&text)))
            });
        }
        #[cfg(feature = "relite")]
        {
            let mut compiled = None;
            bench("regex-lite compile", PATTERN, || { compiled = Some(regex_lite::Regex::new(black_box(PATTERN)).unwrap()); 0 });
            let compiled = compiled.unwrap_or_else(|| regex_lite::Regex::new(PATTERN).unwrap());
            bench("regex-lite find_iter", &work, || compiled.find_iter(black_box(&text)).count() as u32);
            bench("regex-lite captures_iter", &work, || compiled.captures_iter(black_box(&text)).map(|c| c[2].len() as u32).sum());
        }
    }
}

#[cfg(feature = "num")]
mod num {
    use super::*;
    use std::fmt::Write;

    pub fn run() {
        let mut x = Xs(4);
        let ints: Vec<u32> = (0..10_000).map(|_| x.next()).collect();
        let floats: Vec<f64> = ints.iter().take(1000).map(|&value| f64::from(value) / 1000.0).collect();
        bench("fmt u32 (write!)", "10k values", || {
            let mut out = String::with_capacity(16);
            ints.iter().fold(0, |sum, value| { out.clear(); write!(out, "{value}").unwrap(); sum + out.len() as u32 })
        });
        bench("itoa u32", "10k values", || {
            let mut buffer = itoa::Buffer::new();
            ints.iter().fold(0, |sum, &value| sum + buffer.format(value).len() as u32)
        });
        let digits: Vec<String> = ints.iter().map(u32::to_string).collect();
        bench("parse u32", "10k values", || digits.iter().fold(0, |sum, text| sum ^ text.parse::<u32>().unwrap()));
        bench("u64 mul + div", "10k each", || {
            ints.iter().fold(1u64, |sum, &value| {
                (sum.wrapping_mul(u64::from(value) | 1) / (u64::from(value >> 16) | 1)) | 1
            }) as u32
        });
        bench("fmt f64 (write!)", "1k values, soft-float", || {
            let mut out = String::with_capacity(32);
            floats.iter().fold(0, |sum, value| { out.clear(); write!(out, "{value}").unwrap(); sum + out.len() as u32 })
        });
        let texts: Vec<String> = floats.iter().map(f64::to_string).collect();
        bench("parse f64", "1k values, soft-float", || {
            texts.iter().fold(0, |sum, text| sum ^ text.parse::<f64>().unwrap().to_bits() as u32)
        });
        bench("f64 arithmetic", "10k mul + add + div", || {
            let mut total = 0.0f64;
            for &value in &ints { total = (total + f64::from(value) * 1.000_1) / 1.000_2; }
            total.to_bits() as u32
        });
        bench("f32 arithmetic", "10k mul + add + div", || {
            let mut total = 0.0f32;
            for &value in &ints { total = (total + value as f32 * 1.000_1) / 1.000_2; }
            total.to_bits()
        });
    }
}

#[cfg(feature = "search")]
mod search {
    use super::*;

    pub fn run() {
        let mut data = vec![b'a'; 65_536];
        data[65_000] = b'z';
        data[65_001..65_007].copy_from_slice(b"needle");
        bench("iter().position byte", "64 KiB, hit at end, x16", || {
            (0..16).fold(0, |sum, _| sum + black_box(&data).iter().position(|&byte| byte == b'z').unwrap() as u32)
        });
        bench("memchr byte", "64 KiB, hit at end, x16", || {
            (0..16).fold(0, |sum, _| sum + memchr::memchr(b'z', black_box(&data)).unwrap() as u32)
        });
        let text = std::str::from_utf8(&data).unwrap();
        bench("str::find substring", "64 KiB, hit at end, x16", || {
            (0..16).fold(0, |sum, _| sum + black_box(text).find("needle").unwrap() as u32)
        });
        bench("memmem substring", "64 KiB, hit at end, x16", || {
            (0..16).fold(0, |sum, _| sum + memchr::memmem::find(black_box(&data), b"needle").unwrap() as u32)
        });
    }
}

#[cfg(feature = "rng")]
mod rng {
    use super::*;
    use rand::rngs::{SmallRng, StdRng};
    use rand::{Rng, SeedableRng};

    pub fn run() {
        bench("xorshift32 (hand-written)", "100k u32", || { let mut x = Xs(5); (0..100_000).fold(0, |sum, _| sum ^ x.next()) });
        bench("rand SmallRng", "100k u32", || {
            let mut rng = SmallRng::seed_from_u64(5);
            (0..100_000).fold(0, |sum, _| sum ^ rng.random::<u32>())
        });
        bench("rand StdRng (ChaCha12)", "100k u32", || {
            let mut rng = StdRng::seed_from_u64(5);
            (0..100_000).fold(0, |sum, _| sum ^ rng.random::<u32>())
        });
        bench("rand SmallRng range", "100k values in 0..1000", || {
            let mut rng = SmallRng::seed_from_u64(5);
            (0..100_000).fold(0, |sum, _| sum + rng.random_range(0..1000u32))
        });
        bench("rand SmallRng f32", "10k values, soft-float", || {
            let mut rng = SmallRng::seed_from_u64(5);
            (0..10_000).fold(0, |sum, _| sum ^ rng.random::<f32>().to_bits())
        });
    }
}

#[cfg(feature = "small")]
mod small {
    use super::*;
    use smallvec::SmallVec;

    pub fn run() {
        bench("Vec<u32>", "10k vectors of 6 pushes", || {
            (0..10_000u32).fold(0, |sum, index| {
                let mut list = Vec::new();
                for value in 0..6 { list.push(index + value); }
                sum ^ black_box(&list).iter().sum::<u32>()
            })
        });
        bench("Vec::with_capacity(8)", "10k vectors of 6 pushes", || {
            (0..10_000u32).fold(0, |sum, index| {
                let mut list = Vec::with_capacity(8);
                for value in 0..6 { list.push(index + value); }
                sum ^ black_box(&list).iter().sum::<u32>()
            })
        });
        bench("SmallVec<[u32; 8]>", "10k vectors of 6 pushes", || {
            (0..10_000u32).fold(0, |sum, index| {
                let mut list: SmallVec<[u32; 8]> = SmallVec::new();
                for value in 0..6 { list.push(index + value); }
                sum ^ black_box(&list).iter().sum::<u32>()
            })
        });
        bench("String building", "1k strings of 20 pushes", || {
            (0..1000u32).fold(0, |sum, index| {
                let mut text = String::new();
                for part in 0..20 { text.push_str(if (index + part) % 2 == 0 { "ab" } else { "cde" }); }
                sum + black_box(&text).len() as u32
            })
        });
    }
}

#[cfg(feature = "err")]
mod err {
    use super::*;
    use anyhow::Context;

    fn io_fail(index: u32) -> std::io::Result<u32> {
        if black_box(index) % 2 == 0 { Err(std::io::Error::from(std::io::ErrorKind::NotFound)) } else { Ok(index) }
    }

    pub fn run() {
        bench("io::Result, no context", "10k calls, half fail", || {
            (0..10_000).fold(0, |sum, index| sum + io_fail(index).unwrap_or(1))
        });
        bench("anyhow with_context", "10k calls, half fail", || {
            (0..10_000).fold(0, |sum, index| {
                match io_fail(index).with_context(|| format!("reading item {index}")) {
                    Ok(value) => sum + value,
                    Err(error) => sum + error.to_string().len() as u32,
                }
            })
        });
    }
}

mod base {
    use super::*;

    #[inline(never)]
    fn call(value: u32) -> u32 { black_box(value).wrapping_add(1) }

    /// The exec critical-section primitives `std` can choose between.
    fn disable_enable() {
        unsafe {
            std::arch::asm!(
                "move.l 4, {exec}", "lea 0xdff09a, {intena}", "move.w #0x4000, ({intena})", "add.b #1, (294,{exec})",
                "sub.b #1, (294,{exec})", "bge 2f", "move.w #0xc000, ({intena})", "2:",
                exec = out(reg_addr) _, intena = out(reg_addr) _,
            );
        }
    }
    fn forbid_permit() {
        unsafe {
            std::arch::asm!(
                "move.l %a6, -(%sp)", "move.l 4, %a6", "jsr (-132,%a6)", "jsr (-138,%a6)", "move.l (%sp)+, %a6",
                out("d0") _, out("d1") _, out("a0") _, out("a1") _,
            );
        }
    }
    fn inline_forbid_permit() {
        unsafe {
            std::arch::asm!(
                "move.l %a6, -(%sp)", "move.l 4, %a6", "add.b #1, (295,%a6)", "jsr (-138,%a6)", "move.l (%sp)+, %a6",
                out("d0") _, out("d1") _, out("a0") _, out("a1") _,
            );
        }
    }

    pub fn run() {
        bench("DISABLE+ENABLE inline", "100k pairs", || { for _ in 0..100_000 { disable_enable(); } 0 });
        bench("Forbid+Permit calls", "100k pairs", || { for _ in 0..100_000 { forbid_permit(); } 0 });
        bench("FORBID inline+Permit", "100k pairs", || { for _ in 0..100_000 { inline_forbid_permit(); } 0 });
        bench("empty loop", "100k iterations", || (0..100_000u32).fold(0, |sum, index| black_box(sum ^ index)));
        bench("function call", "100k calls", || (0..100_000u32).fold(0, |sum, index| sum ^ call(index)));
        bench("Box<u32> alloc + free", "100k pairs", || {
            (0..100_000u32).fold(0, |sum, index| sum ^ *black_box(Box::new(index)))
        });
        bench("Box<[u8; 600]> alloc + free", "10k pairs (AllocMem path)", || {
            (0..10_000u32).fold(0, |sum, index| sum ^ u32::from(black_box(Box::new([index as u8; 600]))[5]))
        });
        bench("Vec grow 4 to 8", "100k reallocs", || {
            (0..100_000u32).fold(0, |sum, index| {
                let mut list: Vec<u32> = Vec::with_capacity(4);
                list.extend_from_slice(&[index; 4]);
                list.push(index);
                sum ^ black_box(&list)[4]
            })
        });
        bench("Vec::with_capacity(4)", "100k alloc + free", || {
            (0..100_000u32).fold(0, |sum, index| { let list: Vec<u32> = Vec::with_capacity(4); sum ^ index ^ black_box(&list).capacity() as u32 })
        });
        bench("Vec cap 4 + extend 4", "100k", || {
            (0..100_000u32).fold(0, |sum, index| { let mut list: Vec<u32> = Vec::with_capacity(4); list.extend_from_slice(&[index; 4]); sum ^ black_box(&list)[3] })
        });
        bench("Vec cap 8 + 5 pushes", "100k, no growth", || {
            (0..100_000u32).fold(0, |sum, index| { let mut list: Vec<u32> = Vec::with_capacity(8); for _ in 0..5 { list.push(index); } sum ^ black_box(&list)[4] })
        });
        for (label, size, rounds) in [("memcpy 16 B", 16usize, 100_000u32), ("memcpy 64 B", 64, 100_000), ("memcpy 1 KiB", 1024, 10_000)] {
            let source = vec![7u8; size];
            let mut target = vec![0u8; size];
            bench(label, &format!("{rounds} copies"), || {
                for _ in 0..rounds { target[..black_box(size)].copy_from_slice(&source[..black_box(size)]); }
                u32::from(black_box(&target)[size - 1])
            });
        }
        bench("memset 64 B", "100k fills", || {
            let mut target = vec![0u8; 64];
            for index in 0..100_000u32 { target[..black_box(64)].fill(index as u8); }
            u32::from(black_box(&target)[63])
        });
        bench("slice == 64 B", "100k compares", || {
            let (left, right) = (vec![7u8; 64], vec![7u8; 64]);
            (0..100_000u32).fold(0, |sum, _| sum + u32::from(black_box(&left)[..black_box(64)] == right[..]))
        });
        bench("u32 div + rem", "100k each", || (1..100_001u32).fold(0, |sum, index| sum ^ (black_box(0xdead_beefu32) / index) ^ (0xdead_beefu32 % index)));
        bench("u32 mul", "100k", || (0..100_000u32).fold(1, |sum, index| black_box(sum).wrapping_mul(index | 1)));
        bench("memcpy 64 KiB", "x16", || {
            let source = vec![7u8; 65_536];
            let mut target = vec![0u8; 65_536];
            for _ in 0..16 { target.copy_from_slice(black_box(&source)); }
            u32::from(target[65_535])
        });
        bench("Instant::now", "10k calls", || (0..10_000).fold(0, |sum, _| sum ^ Instant::now().elapsed().subsec_nanos()));
        bench("thread_local access", "100k", || {
            thread_local!(static CELL: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
            (0..100_000u32).fold(0, |sum, index| { CELL.with(|cell| cell.set(cell.get() ^ index)); sum }) ^ CELL.with(|cell| cell.get())
        });
        bench("Mutex lock + unlock", "100k uncontended", || {
            let lock = std::sync::Mutex::new(0u32);
            for index in 0..100_000u32 { *lock.lock().unwrap() ^= index; }
            *lock.lock().unwrap()
        });
        bench("RandomState::new", "1k", || {
            use std::hash::BuildHasher;
            (0..1000u32).fold(0, |sum, index| sum ^ std::collections::hash_map::RandomState::new().hash_one(index) as u32)
        });
    }
}

fn main() {
    let only = std::env::args().nth(1);
    let want = |name: &str| only.as_deref().is_none_or(|chosen| chosen == name);
    if want("base") { base::run(); }
    #[cfg(feature = "hash")]
    if want("hash") { hash::run(); }
    #[cfg(feature = "json")]
    if want("json") { json::run(); }
    #[cfg(any(feature = "re", feature = "relite"))]
    if want("re") { re::run(); }
    #[cfg(feature = "num")]
    if want("num") { num::run(); }
    #[cfg(feature = "search")]
    if want("search") { search::run(); }
    #[cfg(feature = "rng")]
    if want("rng") { rng::run(); }
    #[cfg(feature = "small")]
    if want("small") { small::run(); }
    #[cfg(feature = "err")]
    if want("err") { err::run(); }
    let _ = (bench as fn(&str, &str, fn() -> u32), Xs(1).next());
}
