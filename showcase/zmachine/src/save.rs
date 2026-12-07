//! Saved games in Quetzal format, the standard for Z-machine interpreters,
//! so that saves can be exchanged with other interpreters. Quetzal is an
//! IFF file, a container format that began on the Amiga.

use crate::machine::{Frame, Machine, Snapshot};

/// In a frame's flags, the routine's result is thrown away.
const DISCARDS: u8 = 0x10;

/// Addresses are stored in three bytes.
fn address_bytes(address: usize) -> [u8; 3] {
    let [_, high, middle, low] = (address as u32).to_be_bytes();
    [high, middle, low]
}

fn address(bytes: &[u8]) -> usize {
    u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]) as usize
}

fn chunk(form: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    form.extend_from_slice(name);
    form.extend_from_slice(&(data.len() as u32).to_be_bytes());
    form.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        form.push(0);
    }
}

/// The story's release number, serial number and checksum, which tie a
/// save file to the story it came from.
fn identity(machine: &Machine) -> Vec<u8> {
    [
        &machine.memory[0x02..0x04],
        &machine.memory[0x12..0x18],
        &machine.memory[0x1c..0x1e],
    ]
    .concat()
}

pub fn encode(machine: &Machine, snapshot: &Snapshot) -> Vec<u8> {
    let mut form = b"IFZS".to_vec();

    let mut header = identity(machine);
    header.extend_from_slice(&address_bytes(snapshot.pc));
    chunk(&mut form, b"IFhd", &header);

    // Dynamic memory, as its difference from the story file: a changed byte
    // is stored as the difference, a run of unchanged bytes as zero and the
    // run's length less one.
    let mut memory = Vec::new();
    let mut unchanged = 0;
    for (now, original) in snapshot.dynamic.iter().zip(&machine.original) {
        if now == original {
            unchanged += 1;
            continue;
        }
        while unchanged > 0 {
            let run = unchanged.min(256);
            memory.extend([0, (run - 1) as u8]);
            unchanged -= run;
        }
        memory.push(now ^ original);
    }
    chunk(&mut form, b"CMem", &memory);

    let mut stacks = Vec::new();
    for (index, frame) in snapshot.frames.iter().enumerate() {
        let locals_end = frame.locals + frame.local_count as usize;
        let end = snapshot
            .frames
            .get(index + 1)
            .map_or(snapshot.stack.len(), |next| next.locals);
        let discards = frame.result > 0xff;
        stacks.extend_from_slice(&address_bytes(frame.return_pc));
        stacks.push(frame.local_count | if discards && index > 0 { DISCARDS } else { 0 });
        stacks.push(if discards { 0 } else { frame.result as u8 });
        stacks.push(((1u16 << frame.argument_count) - 1) as u8);
        stacks.extend_from_slice(&((end - locals_end) as u16).to_be_bytes());
        for value in &snapshot.stack[frame.locals..end] {
            stacks.extend_from_slice(&value.to_be_bytes());
        }
    }
    chunk(&mut form, b"Stks", &stacks);

    let mut file = b"FORM".to_vec();
    file.extend_from_slice(&(form.len() as u32).to_be_bytes());
    file.append(&mut form);
    file
}

pub fn decode(machine: &Machine, file: &[u8]) -> Result<Snapshot, String> {
    let damaged = || "the file is damaged".to_string();
    if file.len() < 12 || &file[..4] != b"FORM" || &file[8..12] != b"IFZS" {
        return Err("not a saved game".into());
    }
    let mut header = None;
    let mut dynamic = None;
    let mut stacks = None;
    let mut rest = &file[12..];
    while rest.len() >= 8 {
        let length = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let data = rest.get(8..8 + length).ok_or_else(damaged)?;
        match &rest[..4] {
            b"IFhd" => header = Some(data),
            b"CMem" => {
                let mut memory = machine.original.clone();
                let mut address = 0;
                let mut bytes = data.iter();
                while let Some(&byte) = bytes.next() {
                    if byte == 0 {
                        address += *bytes.next().ok_or_else(damaged)? as usize + 1;
                    } else {
                        *memory.get_mut(address).ok_or_else(damaged)? ^= byte;
                        address += 1;
                    }
                }
                dynamic = Some(memory);
            }
            b"UMem" if data.len() == machine.original.len() => dynamic = Some(data.to_vec()),
            b"Stks" => stacks = Some(data),
            _ => {}
        }
        rest = rest.get(8 + length + length % 2..).unwrap_or(&[]);
    }
    let (header, dynamic, mut stacks) = (
        header.ok_or_else(damaged)?,
        dynamic.ok_or_else(damaged)?,
        stacks.ok_or_else(damaged)?,
    );
    if header.len() < 13 {
        return Err(damaged());
    }
    if header[..10] != identity(machine) {
        return Err("the file was saved from a different story".into());
    }

    let mut snapshot = Snapshot {
        dynamic,
        stack: Vec::new(),
        frames: Vec::new(),
        pc: address(&header[10..13]),
    };
    while !stacks.is_empty() {
        let fixed = stacks.get(..8).ok_or_else(damaged)?;
        let local_count = fixed[3] & 0x0f;
        let words = local_count as usize + u16::from_be_bytes([fixed[6], fixed[7]]) as usize;
        let values = stacks.get(8..8 + 2 * words).ok_or_else(damaged)?;
        snapshot.frames.push(Frame {
            return_pc: address(fixed),
            locals: snapshot.stack.len(),
            local_count,
            argument_count: (fixed[5] as u16 + 1).trailing_zeros() as u8,
            result: if fixed[3] & DISCARDS != 0 || snapshot.frames.is_empty() {
                0x100
            } else {
                fixed[4] as u16
            },
        });
        snapshot.stack.extend(
            values
                .chunks(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]])),
        );
        stacks = &stacks[8 + 2 * words..];
    }
    if snapshot.frames.is_empty() {
        return Err(damaged());
    }
    Ok(snapshot)
}
