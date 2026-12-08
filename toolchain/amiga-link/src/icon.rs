//! Writes Workbench `.info` icon files.

use std::ffi::OsString;
use std::fs;

const USAGE: &str = "usage: amiga-link icon tool <file.info> [<program>] | amiga-link icon project <file.info> <default-tool>";

/// Starts a list of tool types `#[derive(ToolTypes)]` leaves in a program:
/// NUL-terminated entries, then an empty one.
const TOOL_TYPES_MARKER: &[u8] = b"NOVUS_TOOLTYPES_V1\0";

#[derive(Clone, Copy)]
pub enum Kind<'a> {
    Tool,
    Project { default_tool: &'a str },
}

const WB_DISK_MAGIC: u16 = 0xE310;
const WB_DISK_VERSION: u16 = 1;
const WB_DISK_REVISION: u32 = 1;
const WB_TOOL: u8 = 3;
const WB_PROJECT: u8 = 4;
const NO_ICON_POSITION: u32 = 0x8000_0000;
const STACK_SIZE: u32 = 4096;
const GFLG_GADGIMAGE: u16 = 0x0004;
const GACT_RELVERIFY_IMMEDIATE: u16 = 0x0003;
const GTYP_BOOLGADGET: u16 = 0x0001;
const WIDTH: u16 = 32;
const HEIGHT: u16 = 20;
const DEPTH: u16 = 2;

// Workbench pens: space is background, # is black, . is white, o is blue.
const ART: [&[u8; WIDTH as usize]; HEIGHT as usize] = [
    b"   ##########################   ",
    b"  #..........................#  ",
    b" #............................# ",
    b"#..............................#",
    b"#..........oooooooooo..........#",
    b"#..........ooooooooooo.........#",
    b"#..........ooo.....ooo.........#",
    b"#..........ooo.....ooo.........#",
    b"#..........ooo.....ooo.........#",
    b"#..........ooooooooooo.........#",
    b"#..........oooooooooo..........#",
    b"#..........ooo...ooo...........#",
    b"#..........ooo....ooo..........#",
    b"#..........ooo.....ooo.........#",
    b"#..........ooo......ooo........#",
    b"#..........ooo.......ooo.......#",
    b"#..............................#",
    b" #............................# ",
    b"  #..........................#  ",
    b"   ##########################   ",
];

fn pen(cell: u8) -> u8 {
    match cell {
        b'#' => 1,
        b'.' => 2,
        b'o' => 3,
        _ => 0,
    }
}

/// The tool types the program's `#[derive(ToolTypes)]` structs declare, in
/// order. A list repeated, or an entry in two lists, is taken once; one name
/// with two different defaults is an error.
pub fn declared_tool_types(program: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    // Names match without regard to case, as FindToolType matches them.
    let name = |entry: &[u8]| entry.split(|&byte| byte == b'=').next().unwrap_or_default().to_ascii_uppercase();
    let value = |entry: &[u8]| entry.iter().position(|&byte| byte == b'=').map(|at| entry[at..].to_vec());
    let mut found: Vec<Vec<u8>> = Vec::new();
    let mut rest = program;
    while let Some(start) = rest.windows(TOOL_TYPES_MARKER.len()).position(|window| window == TOOL_TYPES_MARKER) {
        rest = &rest[start + TOOL_TYPES_MARKER.len()..];
        loop {
            let end = rest.iter().position(|&byte| byte == 0).ok_or("tool type list is not terminated")?;
            let entry = &rest[..end];
            rest = &rest[end + 1..];
            if entry.is_empty() {
                break;
            }
            match found.iter().find(|other| name(other) == name(entry)) {
                Some(other) if value(other) != value(entry) => {
                    return Err(format!("tool type {} has two defaults", String::from_utf8_lossy(&name(entry))));
                }
                Some(_) => {}
                None => found.push(entry.to_vec()),
            }
        }
    }
    Ok(found)
}

pub fn encode(kind: Kind<'_>, tool_types: &[Vec<u8>]) -> Vec<u8> {
    let (icon_type, default_tool) = match kind {
        Kind::Tool => (WB_TOOL, None),
        Kind::Project { default_tool } => (WB_PROJECT, Some(default_tool)),
    };
    let mut out = Vec::new();
    let word = |out: &mut Vec<u8>, value: u16| out.extend_from_slice(&value.to_be_bytes());
    let long = |out: &mut Vec<u8>, value: u32| out.extend_from_slice(&value.to_be_bytes());

    // struct DiskObject. Non-zero pointers only mark data that follows in the file.
    word(&mut out, WB_DISK_MAGIC);
    word(&mut out, WB_DISK_VERSION);
    long(&mut out, 0);
    for value in [0, 0, WIDTH, HEIGHT, GFLG_GADGIMAGE, GACT_RELVERIFY_IMMEDIATE, GTYP_BOOLGADGET] {
        word(&mut out, value);
    }
    for value in [1, 0, 0, 0, 0] {
        long(&mut out, value);
    }
    word(&mut out, 0);
    long(&mut out, WB_DISK_REVISION);
    out.extend_from_slice(&[icon_type, 0]);
    for value in [u32::from(default_tool.is_some()), u32::from(!tool_types.is_empty()), NO_ICON_POSITION, NO_ICON_POSITION, 0, 0, STACK_SIZE] {
        long(&mut out, value);
    }

    // struct Image, followed by its bitplanes.
    for value in [0, 0, WIDTH, HEIGHT, DEPTH] {
        word(&mut out, value);
    }
    long(&mut out, 1);
    out.extend_from_slice(&[(1 << DEPTH) - 1, 0]);
    long(&mut out, 0);
    for plane in 0..DEPTH {
        for row in ART {
            for cells in row.chunks(8) {
                out.push(cells.iter().fold(0, |byte, &cell| byte << 1 | (pen(cell) >> plane & 1)));
            }
        }
    }

    if let Some(tool) = default_tool {
        long(&mut out, tool.len() as u32 + 1);
        out.extend_from_slice(tool.as_bytes());
        out.push(0);
    }
    // The array's size in bytes with its NULL, then each string's length with its NUL.
    if !tool_types.is_empty() {
        long(&mut out, (tool_types.len() as u32 + 1) * 4);
        for entry in tool_types {
            long(&mut out, entry.len() as u32 + 1);
            out.extend_from_slice(entry);
            out.push(0);
        }
    }
    out
}

pub fn run(arguments: &[OsString]) -> Result<(), String> {
    let (output, bytes) = match arguments {
        [kind, output] if kind == "tool" => (output, encode(Kind::Tool, &[])),
        [kind, output, program] if kind == "tool" => {
            let program = fs::read(program).map_err(|error| format!("{}: {error}", program.display()))?;
            (output, encode(Kind::Tool, &declared_tool_types(&program)?))
        }
        [kind, output, tool] if kind == "project" => {
            let default_tool = tool.to_str().filter(|text| !text.is_empty() && text.is_ascii());
            let default_tool = default_tool.ok_or("default tool must be non-empty ASCII")?;
            (output, encode(Kind::Project { default_tool }, &[]))
        }
        _ => return Err(USAGE.into()),
    };
    fs::write(output, bytes).map_err(|error| format!("{}: {error}", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
    }

    fn long(bytes: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn tool_icon_matches_disk_object_layout() {
        let icon = encode(Kind::Tool, &[]);
        assert_eq!(icon.len(), 78 + 20 + 160);
        assert_eq!(word(&icon, 0), 0xE310);
        assert_eq!(word(&icon, 2), 1);
        assert_eq!((word(&icon, 12), word(&icon, 14)), (32, 20));
        assert_ne!(long(&icon, 22), 0, "gadget must have an image");
        assert_eq!(long(&icon, 26), 0, "no selected image follows");
        assert_eq!(long(&icon, 44), 1, "OS 2 icon revision");
        assert_eq!(icon[48], 3, "WBTOOL");
        assert_eq!(long(&icon, 50), 0, "tools have no default tool");
        assert_eq!(long(&icon, 58), 0x8000_0000);
        assert_eq!(long(&icon, 62), 0x8000_0000);
        assert_eq!(long(&icon, 74), 4096);
        assert_eq!((word(&icon, 82), word(&icon, 84), word(&icon, 86)), (32, 20, 2));
        assert_eq!(icon[92], 3, "both planes are stored");
    }

    #[test]
    fn image_planes_encode_pen_numbers() {
        let icon = encode(Kind::Tool, &[]);
        let pixel = |x: usize, y: usize| {
            let bit = |plane: usize| icon[98 + plane * 80 + y * 4 + x / 8] >> (7 - x % 8) & 1;
            bit(0) | bit(1) << 1
        };
        assert_eq!(pixel(0, 0), 0, "transparent corner");
        assert_eq!(pixel(3, 0), 1, "black border");
        assert_eq!(pixel(3, 3), 2, "white face");
        assert_eq!(pixel(11, 4), 3, "blue letter");
    }

    #[test]
    fn project_icon_stores_default_tool() {
        let icon = encode(Kind::Project { default_tool: "SYS:Tools/App" }, &[]);
        assert_eq!(icon[48], 4, "WBPROJECT");
        assert_ne!(long(&icon, 50), 0);
        assert_eq!(long(&icon, 54), 0, "no tool types");
        assert_eq!(long(&icon, 258), 14, "length includes NUL");
        assert_eq!(&icon[262..], b"SYS:Tools/App\0");
    }

    #[test]
    fn tool_types_follow_the_image() {
        let icon = encode(Kind::Tool, &[b"CX_PRIORITY=0".to_vec(), b"DONOTWAIT".to_vec()]);
        assert_ne!(long(&icon, 54), 0, "the icon has tool types");
        assert_eq!(long(&icon, 258), 12, "two entries and the NULL");
        assert_eq!(long(&icon, 262), 14);
        assert_eq!(&icon[266..280], b"CX_PRIORITY=0\0");
        assert_eq!(long(&icon, 280), 10);
        assert_eq!(&icon[284..], b"DONOTWAIT\0");
    }

    #[test]
    fn programs_declare_their_tool_types() {
        let mut program = b"\0\0\x03\xf3code".to_vec();
        program.extend_from_slice(b"NOVUS_TOOLTYPES_V1\0WIDTH=640\0DONOTWAIT=NO\0\0more");
        program.extend_from_slice(b"NOVUS_TOOLTYPES_V1\0width=640\0PUBSCREEN=Work bench\0\0");
        let found = declared_tool_types(&program).unwrap();
        assert_eq!(found, [b"WIDTH=640".to_vec(), b"DONOTWAIT=NO".to_vec(), b"PUBSCREEN=Work bench".to_vec()]);
        assert!(declared_tool_types(b"no tool types").unwrap().is_empty());
        let twice = declared_tool_types(b"NOVUS_TOOLTYPES_V1\0A=1\0\0NOVUS_TOOLTYPES_V1\0a=2\0\0");
        assert!(twice.unwrap_err().contains("two defaults"));
        assert!(declared_tool_types(b"NOVUS_TOOLTYPES_V1\0A=1").unwrap_err().contains("not terminated"));
    }
}
