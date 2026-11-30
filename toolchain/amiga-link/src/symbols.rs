//! Resolves hunk offsets in crash reports to Rust function names.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};

const USAGE: &str = "usage: amiga-link symbolize <program.sym> [crash-report]";

pub struct Symbols {
    sizes: Vec<u32>,
    hunks: Vec<Vec<(u32, String)>>,
}

const HUNK_CODE: u32 = 0x3E9;
const HUNK_DATA: u32 = 0x3EA;
const HUNK_BSS: u32 = 0x3EB;
const HUNK_RELOC32: u32 = 0x3EC;
const HUNK_RELOC16: u32 = 0x3ED;
const HUNK_RELOC8: u32 = 0x3EE;
const HUNK_SYMBOL: u32 = 0x3F0;
const HUNK_DEBUG: u32 = 0x3F1;
const HUNK_END: u32 = 0x3F2;
const HUNK_HEADER: u32 = 0x3F3;
const HUNK_DREL32: u32 = 0x3F7;
const HUNK_RELOC32SHORT: u32 = 0x3FC;
const HUNK_RELRELOC32: u32 = 0x3FD;
const HUNK_TYPE_MASK: u32 = 0x3FFF_FFFF;
const EXPLICIT_MEMORY_FLAGS: u32 = 3;

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self.position.checked_add(length).ok_or("hunk length overflows")?;
        let bytes = self.data.get(self.position..end).ok_or("symbol file is truncated")?;
        self.position = end;
        Ok(bytes)
    }

    fn long(&mut self) -> Result<u32, String> {
        let bytes = self.bytes(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn word(&mut self) -> Result<u16, String> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn longs(&mut self, count: u32) -> Result<&'a [u8], String> {
        self.bytes((count as usize).checked_mul(4).ok_or("hunk length overflows")?)
    }

    fn skip_relocations(&mut self) -> Result<(), String> {
        loop {
            let count = self.long()?;
            if count == 0 {
                return Ok(());
            }
            self.long()?;
            self.longs(count)?;
        }
    }

    fn skip_short_relocations(&mut self) -> Result<(), String> {
        loop {
            let count = self.word()?;
            if count == 0 {
                break;
            }
            self.word()?;
            self.bytes(usize::from(count) * 2)?;
        }
        if self.position % 4 != 0 {
            self.word()?;
        }
        Ok(())
    }

    fn symbols(&mut self, output: &mut Vec<(u32, String)>) -> Result<(), String> {
        loop {
            let header = self.long()?;
            if header == 0 {
                return Ok(());
            }
            let name = self.longs(header & 0x00FF_FFFF)?;
            let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len());
            let value = self.long()?;
            output.push((value, String::from_utf8_lossy(&name[..end]).into_owned()));
        }
    }
}

pub fn parse(data: &[u8]) -> Result<Symbols, String> {
    let mut reader = Reader { data, position: 0 };
    if reader.long()? != HUNK_HEADER {
        return Err("not an AmigaOS executable".into());
    }
    loop {
        let length = reader.long()?;
        if length == 0 {
            break;
        }
        reader.longs(length)?;
    }
    reader.long()?;
    let first = reader.long()?;
    let last = reader.long()?;
    let count = last.checked_sub(first).and_then(|span| span.checked_add(1)).ok_or("bad hunk table")?;
    let mut sizes = Vec::new();
    for _ in 0..count {
        let entry = reader.long()?;
        if entry >> 30 == EXPLICIT_MEMORY_FLAGS {
            reader.long()?;
        }
        sizes.push((entry & HUNK_TYPE_MASK).checked_mul(4).ok_or("bad hunk size")?);
    }

    let mut hunks = vec![Vec::new(); sizes.len()];
    let mut index = 0;
    while reader.position < data.len() {
        match reader.long()? & HUNK_TYPE_MASK {
            HUNK_CODE | HUNK_DATA | HUNK_DEBUG => {
                let length = reader.long()?;
                reader.longs(length)?;
            }
            HUNK_BSS => {
                reader.long()?;
            }
            HUNK_RELOC32 | HUNK_RELOC16 | HUNK_RELOC8 => reader.skip_relocations()?,
            HUNK_RELOC32SHORT | HUNK_DREL32 | HUNK_RELRELOC32 => reader.skip_short_relocations()?,
            HUNK_SYMBOL => {
                let symbols = hunks.get_mut(index).ok_or("symbols after the last hunk")?;
                reader.symbols(symbols)?;
            }
            HUNK_END => index += 1,
            other => return Err(format!("unsupported hunk type ${other:X}")),
        }
    }
    for symbols in &mut hunks {
        symbols.sort();
    }
    Ok(Symbols { sizes, hunks })
}

impl Symbols {
    fn resolve(&self, hunk: usize, offset: u32) -> Option<String> {
        let symbols = self.hunks.get(hunk)?;
        let index = symbols.partition_point(|(value, _)| *value <= offset);
        let (value, name) = symbols.get(index.checked_sub(1)?)?;
        Some(format!("{:#}+{:#x}", rustc_demangle::demangle(name), offset - value))
    }
}

fn location(line: &str) -> Option<(usize, u32)> {
    let rest = line.split("hunk ").nth(1)?;
    let (hunk, offset) = rest.split_once("+$")?;
    Some((hunk.parse().ok()?, u32::from_str_radix(offset.get(..8)?, 16).ok()?))
}

/// Offsets from another build would resolve to plausible but wrong names.
fn check_build(symbols: &Symbols, report: &str) -> Result<(), String> {
    let line = report.lines().find_map(|line| line.strip_prefix("Hunks:")).ok_or("report has no Hunks line")?;
    let sizes: Option<Vec<u32>> = line
        .split_whitespace()
        .map(|entry| u32::from_str_radix(entry.split_once("=$")?.1, 16).ok())
        .collect();
    if sizes.as_ref() == Some(&symbols.sizes) {
        Ok(())
    } else {
        Err("this report came from a different build than the symbol file".into())
    }
}

pub fn annotate(symbols: &Symbols, report: &str) -> Result<String, String> {
    check_build(symbols, report)?;
    let mut output = String::with_capacity(report.len());
    for line in report.lines() {
        output.push_str(line);
        if let Some(name) = location(line).and_then(|(hunk, offset)| symbols.resolve(hunk, offset)) {
            output.push_str("  ");
            output.push_str(&name);
        }
        output.push('\n');
    }
    Ok(output)
}

pub fn run(arguments: &[OsString]) -> Result<(), String> {
    let (symbols, report) = match arguments {
        [symbols] => {
            let mut report = String::new();
            io::stdin().read_to_string(&mut report).map_err(|error| format!("stdin: {error}"))?;
            (symbols, report)
        }
        [symbols, path] => {
            let report = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
            (symbols, String::from_utf8_lossy(&report).into_owned())
        }
        _ => return Err(USAGE.into()),
    };
    let data = fs::read(symbols).map_err(|error| format!("{}: {error}", symbols.display()))?;
    print!("{}", annotate(&parse(&data)?, &report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.resize(text.len().div_ceil(4) * 4, 0);
        bytes
    }

    fn sample() -> Vec<u8> {
        let mut file = Vec::new();
        let mut long = |value: u32| file.extend_from_slice(&value.to_be_bytes());
        for value in [0x3F3, 0, 1, 0, 0, 4, 0x3E9, 4, 0, 0, 0, 0, 0x3F0] {
            long(value);
        }
        for (text, value) in [("alpha", 0), ("_RNvC7mycrate3foo", 8)] {
            let encoded = name(text);
            file.extend_from_slice(&((encoded.len() / 4) as u32).to_be_bytes());
            file.extend_from_slice(&encoded);
            file.extend_from_slice(&(value as u32).to_be_bytes());
        }
        for value in [0u32, 0x3F2] {
            file.extend_from_slice(&value.to_be_bytes());
        }
        file
    }

    #[test]
    fn annotates_addresses_with_nearest_symbol() {
        let symbols = parse(&sample()).unwrap();
        let report = "PC $00C00003 hunk 0+$00000003\n  $00C0000A hunk 0+$0000000A\nHunks: 0=$00000010\n";
        let output = annotate(&symbols, report).unwrap();
        assert!(output.contains("hunk 0+$00000003  alpha+0x3\n"), "{output}");
        assert!(output.contains("hunk 0+$0000000A  mycrate::foo+0x2\n"), "{output}");
    }

    #[test]
    fn rejects_report_from_another_build() {
        let symbols = parse(&sample()).unwrap();
        let error = annotate(&symbols, "PC $1 hunk 0+$00000003\nHunks: 0=$00000014\n").err().unwrap();
        assert!(error.contains("different build"), "{error}");
    }

    #[test]
    fn rejects_truncated_file() {
        let mut file = sample();
        file.truncate(file.len() - 6);
        assert!(parse(&file).is_err());
    }
}
