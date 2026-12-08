//! `include_ilbm!`: an IFF ILBM picture decoded at compile time into planar
//! data in chip RAM, its colours, and its display mode.

use proc_macro2::{Literal, TokenStream};
use quote::quote;
use std::path::Path;
use syn::LitStr;

/// A decoded picture: each plane in turn, then the mask plane if any.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ilbm {
    pub width: u16,
    pub height: u16,
    pub depth: u8,
    pub masked: bool,
    pub mode: u32,
    pub palette: Vec<u32>,
    pub planes: Vec<u8>,
}

/// Expands `include_ilbm!("file")`, with `file` relative to `directory`,
/// the directory of the source file that names it.
pub(crate) fn expand(input: TokenStream, directory: &Path) -> syn::Result<TokenStream> {
    let name: LitStr = syn::parse2(input)?;
    let path = directory.join(name.value());
    let bytes = std::fs::read(&path).map_err(|error| syn::Error::new(name.span(), format!("cannot read `{}`: {error}", path.display())))?;
    let picture = parse(&bytes).map_err(|message| syn::Error::new(name.span(), format!("`{}`: {message}", name.value())))?;
    // Rebuild when the file changes.
    let tracked = std::fs::canonicalize(&path).unwrap_or(path).to_string_lossy().into_owned();
    let Ilbm { width, height, depth, masked, mode, palette, planes } = picture;
    let size = planes.len();
    let planes = Literal::byte_string(&planes);
    let colours = palette.len();
    Ok(quote! {{
        const _: &[u8] = include_bytes!(#tracked);
        ::amiga::chip! {
            static __AMIGA_PICTURE: [u8; #size] = *#planes;
        }
        static __AMIGA_PALETTE: [u32; #colours] = [#(#palette),*];
        ::amiga::game::Picture::__new(&__AMIGA_PICTURE, &__AMIGA_PALETTE, #width, #height, #depth, #masked, #mode)
    }})
}

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Decodes an ILBM file, or says why it cannot be shown.
pub(crate) fn parse(bytes: &[u8]) -> Result<Ilbm, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"FORM" {
        return Err("not an IFF file".into());
    }
    if &bytes[8..12] != b"ILBM" {
        return Err(format!("not an ILBM picture: the FORM is `{}`", String::from_utf8_lossy(&bytes[8..12])));
    }
    let end = (8 + be32(bytes, 4) as usize).min(bytes.len());
    let (mut header, mut cmap, mut camg, mut body) = (None, None, None, None);
    let mut at = 12;
    while at + 8 <= end {
        let id = &bytes[at..at + 4];
        let size = be32(bytes, at + 4) as usize;
        let data = bytes.get(at + 8..at + 8 + size).ok_or_else(|| format!("the `{}` chunk is cut short", String::from_utf8_lossy(id)))?;
        match id {
            b"BMHD" => header = Some(data),
            b"CMAP" => cmap = Some(data),
            b"CAMG" if size >= 4 => camg = Some(be32(data, 0)),
            b"BODY" => body = Some(data),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    let header = header.ok_or("no BMHD header")?;
    if header.len() < 20 {
        return Err("the BMHD header is too short".into());
    }
    let (width, height, depth, masking, compression) = (be16(header, 0), be16(header, 2), header[8], header[9], header[10]);
    let transparent = be16(header, 12);
    if width == 0 || height == 0 {
        return Err("the picture is empty".into());
    }
    if width > 0x7FFF || height > 0x7FFF {
        return Err(format!("the picture is {width} by {height}; graphics.library draws at most 32767 by 32767"));
    }
    if depth == 0 {
        return Err("the picture has no planes".into());
    }
    if depth > 8 {
        return Err(format!("too many planes: {depth}; the Amiga shows at most 8 (true-colour pictures need converting)"));
    }
    match masking {
        0..=2 => {}
        3 => return Err("lasso masking (3) is not supported".into()),
        other => return Err(format!("unknown masking method {other}")),
    }
    if compression > 1 {
        return Err(format!("unsupported compression method {compression}: only none (0) and ByteRun1 (1)"));
    }
    let body = body.ok_or("no BODY")?;

    let row_bytes = (width as usize).div_ceil(16) * 2;
    let body_planes = depth as usize + (masking == 1) as usize;
    let mut interleaved = vec![0u8; row_bytes * body_planes * height as usize];
    if compression == 1 {
        let filled = unpack(body, &mut interleaved);
        if filled < interleaved.len() {
            return Err(format!("the BODY ends early, at row {}", filled / (row_bytes * body_planes)));
        }
    } else if body.len() < interleaved.len() {
        return Err(format!("the BODY ends early, at row {}", body.len() / (row_bytes * body_planes)));
    } else {
        let size = interleaved.len();
        interleaved.copy_from_slice(&body[..size]);
    }

    // Plane after plane, rather than row after row.
    let masked = masking != 0;
    let plane_size = row_bytes * height as usize;
    let mut planes = vec![0u8; plane_size * (depth as usize + masked as usize)];
    for y in 0..height as usize {
        for plane in 0..body_planes {
            let from = (y * body_planes + plane) * row_bytes;
            let to = plane * plane_size + y * row_bytes;
            planes[to..to + row_bytes].copy_from_slice(&interleaved[from..from + row_bytes]);
        }
    }
    if masking == 2 {
        let mask = depth as usize * plane_size;
        for y in 0..height as usize {
            for x in 0..width as usize {
                let at = y * row_bytes + x / 8;
                let bit = 0x80u8 >> (x % 8);
                let colour = (0..depth as usize).fold(0u16, |colour, plane| colour | (((planes[plane * plane_size + at] & bit != 0) as u16) << plane));
                if colour != transparent {
                    planes[mask + at] |= bit;
                }
            }
        }
    }

    let palette = match cmap {
        Some(cmap) => palette(cmap),
        // No colours: a grey ramp, black to white.
        None => {
            let count = 1u32 << depth;
            (0..count).map(|index| (index * 255 / (count - 1)) * 0x010101).collect()
        }
    };
    let mode = match camg {
        Some(camg) => sanitize_camg(camg),
        None => guess_mode(width, height, depth, palette.len()),
    };
    Ok(Ilbm { width, height, depth, masked, mode, palette, planes })
}

/// `CMAP` entries as `0xRRGGBB`, at most 256. Old programs wrote 4-bit
/// components in the high nibble; those are widened to 8 bits.
fn palette(cmap: &[u8]) -> Vec<u32> {
    let cmap = &cmap[..(cmap.len() / 3 * 3).min(256 * 3)];
    let four_bit = cmap.iter().all(|component| component & 0x0F == 0);
    cmap.chunks(3)
        .map(|rgb| rgb.iter().fold(0, |colour, &c| colour << 8 | if four_bit { c | c >> 4 } else { c } as u32))
        .collect()
}

// View mode bits of `CAMG`, from graphics/view.h and graphics/modeid.h.
const LACE: u32 = 0x0004;
const EXTRA_HALFBRITE: u32 = 0x0080;
const GENLOCK_VIDEO: u32 = 0x0002;
const GENLOCK_AUDIO: u32 = 0x0100;
const HAM: u32 = 0x0800;
const EXTENDED_MODE: u32 = 0x1000;
const VP_HIDE: u32 = 0x2000;
const SPRITES: u32 = 0x4000;
const HIRES: u32 = 0x8000;
const MONITOR_ID_MASK: u32 = 0xFFFF_1000;

/// The display mode a `CAMG` chunk names, without what must not reach a
/// display: junk in the upper word, which early programs left there, and, in
/// a mode from before the display database, the bits that are not about the
/// picture.
fn sanitize_camg(camg: u32) -> u32 {
    let mut mode = camg;
    if mode & 0xFFFF_0000 != 0 && mode & EXTENDED_MODE == 0 {
        mode &= 0xFFFF;
    }
    if mode & MONITOR_ID_MASK == 0 {
        mode &= !(SPRITES | VP_HIDE | GENLOCK_AUDIO | GENLOCK_VIDEO);
    }
    mode
}

/// The display mode for a picture without `CAMG`: high resolution and
/// interlace from its size, and for six planes hold-and-modify or half-brite,
/// whichever its number of colours fits.
fn guess_mode(width: u16, height: u16, depth: u8, colours: usize) -> u32 {
    let mut mode = 0;
    if width > 400 {
        mode |= HIRES;
    }
    if height > 300 {
        mode |= LACE;
    }
    if depth == 6 {
        mode |= if colours > 16 { EXTRA_HALFBRITE } else { HAM };
    }
    mode
}

/// Unpacks ByteRun1 data into `out`, as much as fills it. Returns how many
/// bytes of `out` were filled: fewer when the data ends early.
pub(crate) fn unpack(mut packed: &[u8], out: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < out.len() {
        let [control, rest @ ..] = packed else { break };
        let room = out.len() - filled;
        match *control as i8 {
            // A no-op.
            -128 => packed = rest,
            // The next count + 1 bytes, literally.
            count @ 0.. => {
                let take = (count as usize + 1).min(room);
                let Some(literal) = rest.get(..take) else { break };
                out[filled..filled + take].copy_from_slice(literal);
                filled += take;
                packed = rest.get(count as usize + 1..).unwrap_or_default();
            }
            // The next byte, 1 - count times.
            count => {
                let [byte, rest @ ..] = rest else { break };
                let take = ((1 - count as isize) as usize).min(room);
                out[filled..filled + take].fill(*byte);
                filled += take;
                packed = rest;
            }
        }
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::{Ilbm, parse, unpack};

    /// Writes an ILBM file around `body`, the BODY chunk as stored.
    #[allow(clippy::too_many_arguments)]
    fn ilbm(width: u16, height: u16, depth: u8, masking: u8, compression: u8, cmap: &[u8], camg: Option<u32>, body: &[u8]) -> Vec<u8> {
        let mut bmhd = Vec::new();
        bmhd.extend(width.to_be_bytes());
        bmhd.extend(height.to_be_bytes());
        bmhd.extend([0, 0, 0, 0, depth, masking, compression, 0]);
        bmhd.extend(1u16.to_be_bytes()); // transparent colour
        bmhd.extend([10, 11]);
        bmhd.extend(width.to_be_bytes());
        bmhd.extend(height.to_be_bytes());
        let mut chunks = vec![(*b"BMHD", bmhd), (*b"CMAP", cmap.to_vec())];
        if let Some(camg) = camg {
            chunks.push((*b"CAMG", camg.to_be_bytes().to_vec()));
        }
        chunks.push((*b"BODY", body.to_vec()));
        let mut form = b"ILBM".to_vec();
        for (id, data) in chunks {
            form.extend(id);
            form.extend((data.len() as u32).to_be_bytes());
            form.extend(&data);
            if data.len() % 2 == 1 {
                form.push(0);
            }
        }
        let mut file = b"FORM".to_vec();
        file.extend((form.len() as u32).to_be_bytes());
        file.extend(form);
        file
    }

    #[test]
    fn unpacks_byterun1() {
        // The ByteRun1 example from the EA IFF ILBM specification's appendix.
        let packed = [0xFE, 0xAA, 0x02, 0x80, 0x00, 0x2A, 0xFD, 0xAA, 0x80, 0x03, 0x80, 0x00, 0x2A, 0x22, 0xF7, 0xAA];
        let expected = [
            0xAA, 0xAA, 0xAA, 0x80, 0x00, 0x2A, 0xAA, 0xAA, 0xAA, 0xAA, 0x80, 0x00, 0x2A, 0x22, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA,
            0xAA, 0xAA,
        ];
        let mut out = [0u8; 24];
        assert_eq!(unpack(&packed, &mut out), 24);
        assert_eq!(out, expected);
        // Ends early; a literal run cut short fills nothing.
        let mut out = [0u8; 4];
        assert_eq!(unpack(&[0xFF, 7, 0x03, 1], &mut out), 2);
        assert_eq!(out[..2], [7, 7]);
    }

    #[test]
    fn decodes_planes_palette_and_mode() {
        // 16 by 2, 2 planes: row 0 is colours 3 2 1 0 then zero, row 1 is
        // colour 1 at x = 1 and colour 2 at x = 7.
        let body = [0b1010_0000, 0, 0b1100_0000, 0, 0b0100_0000, 0, 0b0000_0001, 0];
        let raw = ilbm(16, 2, 2, 0, 0, &[0, 0, 0, 0xF0, 0, 0, 0, 0xF0, 0, 0, 0, 0xF0], Some(0x8004), &body);
        let picture = parse(&raw).unwrap();
        assert_eq!(picture, Ilbm {
            width: 16,
            height: 2,
            depth: 2,
            masked: false,
            mode: 0x8004,
            palette: vec![0, 0xFF0000, 0xFF00, 0xFF],
            planes: vec![0b1010_0000, 0, 0b0100_0000, 0, 0b1100_0000, 0, 0b0000_0001, 0],
        });
        // The same rows packed with ByteRun1, each a literal of two bytes.
        let packed = [0x01, 0b1010_0000, 0, 0x01, 0b1100_0000, 0, 0x01, 0b0100_0000, 0, 0x01, 1, 0];
        let raw = ilbm(16, 2, 2, 0, 1, &[0, 0, 0, 0xFF, 0, 0, 0, 0xFF, 0, 0, 0, 0xFF], None, &packed);
        let packed_picture = parse(&raw).unwrap();
        assert_eq!(packed_picture.planes, picture.planes);
        assert_eq!(packed_picture.mode, 0);
    }

    #[test]
    fn masks() {
        // Mask plane stored in the body (masking 1).
        let body = [0b1000_0000, 0, 0b1100_0000, 0];
        let picture = parse(&ilbm(16, 1, 1, 1, 0, &[0, 0, 0, 255, 255, 255], None, &body)).unwrap();
        assert!(picture.masked);
        assert_eq!(picture.planes, [0b1000_0000, 0, 0b1100_0000, 0]);
        // Transparent colour 1 (masking 2): the mask clears where colour 1 is.
        let body = [0b0110_0000, 0];
        let picture = parse(&ilbm(16, 1, 1, 2, 0, &[0, 0, 0, 255, 255, 255], None, &body)).unwrap();
        assert_eq!(picture.planes, [0b0110_0000, 0, 0b1001_1111, 0xFF]);
    }

    #[test]
    fn guesses_and_cleans_modes() {
        let body = vec![0u8; 80 * 6 * 2];
        let picture = parse(&ilbm(640, 2, 6, 0, 0, &[0; 32 * 3], None, &body)).unwrap();
        assert_eq!(picture.mode, 0x8000 | 0x0080);
        let body = vec![0u8; 40 * 6];
        assert_eq!(parse(&ilbm(320, 1, 6, 0, 0, &[0; 16 * 3], None, &body)).unwrap().mode, 0x0800);
        // Junk in the upper word and sprite bits go; a PAL mode identifier stays.
        let body = vec![0u8; 40];
        assert_eq!(parse(&ilbm(320, 1, 1, 0, 0, &[0; 6], Some(0x1234_4004), &body)).unwrap().mode, 0x0004);
        assert_eq!(parse(&ilbm(320, 1, 1, 0, 0, &[0; 6], Some(0x0002_9000), &body)).unwrap().mode, 0x0002_9000);
    }

    #[test]
    fn rejects_what_it_cannot_show() {
        let body = [0u8; 4];
        let error = |raw: Vec<u8>| parse(&raw).unwrap_err();
        assert_eq!(error(b"not an iff file".to_vec()), "not an IFF file");
        let mut pbm = ilbm(16, 1, 1, 0, 0, &[0; 6], None, &body);
        pbm[8..12].copy_from_slice(b"PBM ");
        assert_eq!(error(pbm), "not an ILBM picture: the FORM is `PBM `");
        assert!(error(ilbm(16, 1, 24, 0, 0, &[], None, &[0; 48])).starts_with("too many planes: 24"));
        assert_eq!(error(ilbm(16, 1, 1, 0, 2, &[0; 6], None, &body)), "unsupported compression method 2: only none (0) and ByteRun1 (1)");
        assert_eq!(error(ilbm(16, 1, 1, 3, 0, &[0; 6], None, &body)), "lasso masking (3) is not supported");
        assert_eq!(error(ilbm(16, 1, 0, 0, 0, &[0; 6], None, &body)), "the picture has no planes");
        assert_eq!(error(ilbm(0, 1, 1, 0, 0, &[0; 6], None, &body)), "the picture is empty");
        assert_eq!(error(ilbm(16, 4, 1, 0, 0, &[0; 6], None, &body)), "the BODY ends early, at row 2");
        assert_eq!(error(ilbm(16, 4, 1, 0, 1, &[0; 6], None, &[0x01, 0, 0])), "the BODY ends early, at row 1");
        let mut cut = ilbm(16, 1, 1, 0, 0, &[0; 6], None, &body);
        cut.truncate(cut.len() - 2);
        assert_eq!(error(cut), "the `BODY` chunk is cut short");
    }
}
