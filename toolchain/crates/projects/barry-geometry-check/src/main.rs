#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

mod oracle;

#[cfg(target_os = "amigaos")]
use core::fmt::Write;

#[cfg(target_os = "amigaos")]
extern crate alloc;

#[cfg(target_os = "amigaos")]
const PIXELS: usize = oracle::COLS * oracle::ROWS;

#[cfg(target_os = "amigaos")]
const fn area_words() -> [u16; 8] {
    let mut words = [0; 8];
    let mut index = 0;
    while index < words.len() {
        words[index] = 0xa35c ^ (0x1749 * index as u16);
        index += 1;
    }
    words
}

#[cfg(target_os = "amigaos")]
amiga::chip! {
    static AREA_PATTERN: [u16; 8] = area_words();
}

#[cfg(target_os = "amigaos")]
fn prepare(
    pixels: &mut amiga::PrivatePixels<'_>, expected: &mut [u16],
    upload8: &mut [u8], depth: u8,
) -> bool {
    for (index, value) in expected.iter_mut().enumerate() {
        *value = ((index as u32 * 0x137 + 0x5a39) & if depth == 8 { 255 } else { 65535 }) as u16;
        if depth == 8 { upload8[index] = *value as u8; }
    }
    pixels.set_write_mask(255);
    if !pixels.set_draw_mode(0) { return false; }
    pixels.clear_area_pattern();
    let uploaded = if depth == 8 {
        pixels.write_indexed_pixels(oracle::ORIGIN_X as u16, oracle::ORIGIN_Y as u16,
            oracle::COLS as u16, oracle::ROWS as u16, upload8)
    } else {
        pixels.write_rgb565_pixels(oracle::ORIGIN_X as u16, oracle::ORIGIN_Y as u16,
            oracle::COLS as u16, oracle::ROWS as u16, expected)
    };
    pixels.set_pens(0xb6, 0x29);
    uploaded
}

#[cfg(target_os = "amigaos")]
fn verify(
    pixels: &mut amiga::PrivatePixels<'_>, expected: &[u16],
    read8: &mut [u8], read16: &mut [u16], depth: u8,
    stage: &str, case: u32, hash: &mut u32, out: &mut impl core::fmt::Write,
) -> bool {
    let read = if depth == 8 {
        pixels.read_indexed_pixels(oracle::ORIGIN_X as u16, oracle::ORIGIN_Y as u16,
            oracle::COLS as u16, oracle::ROWS as u16, read8)
    } else {
        pixels.read_rgb565_pixels(oracle::ORIGIN_X as u16, oracle::ORIGIN_Y as u16,
            oracle::COLS as u16, oracle::ROWS as u16, read16)
    };
    if !read { return false; }
    for index in 0..PIXELS {
        let got = if depth == 8 { u16::from(read8[index]) } else { read16[index] };
        if got != expected[index] {
            let _ = writeln!(out,
                "FAIL_BARRY_GEOMETRY stage={stage} case={case} x={} y={} got={got:04x} expected={:04x}",
                index % oracle::COLS, index / oracle::COLS, expected[index]);
            return false;
        }
        *hash = (*hash ^ u32::from(got)).wrapping_mul(16_777_619);
    }
    true
}

#[cfg(target_os = "amigaos")]
fn buffer<T: Default + Clone>(len: usize) -> Result<alloc::vec::Vec<T>, ()> {
    let mut data = alloc::vec::Vec::new();
    data.try_reserve_exact(len).map_err(|_| ())?;
    data.resize(len, T::default());
    Ok(data)
}

#[cfg(target_os = "amigaos")]
fn run_depth(depth: u8, out: &mut impl core::fmt::Write) -> Result<(), ()> {
    use amiga::{Exec, Graphics, Intuition, Picasso96, sys};

    let exec = Exec::attach().map_err(|_| ())?;
    let graphics = Graphics::open(&exec).map_err(|_| ())?;
    let intuition = Intuition::open(&exec).map_err(|_| ())?;
    let picasso = match Picasso96::open() {
        Ok(picasso) => picasso,
        Err(_) => {
            let _ = writeln!(out, "FAIL_BARRY_GEOMETRY required library/timer unavailable");
            return Err(());
        }
    };
    let format = if depth == 8 { sys::p96::RGBFB_CLUT } else { sys::p96::RGBFB_R5G6B5 };
    let mut display = None;
    picasso.visit_modes(|mode| {
        if mode.board_name.to_bytes() == b"Miggy1200" && mode.rgb_format == format
            && mode.dimensions_complete && mode.max_depth == u16::from(depth)
            && mode.width == 720 && mode.height == 480
        {
            display = Some(mode.id);
            false
        } else { true }
    }).map_err(|_| ())?;
    let Some(display) = display else {
        let _ = writeln!(out, "FAIL_BARRY_GEOMETRY no mode depth={depth}");
        return Err(());
    };

    let timer_exec = sys::Exec::open(37).map_err(|_| ())?;
    let port = timer_exec.CreateMsgPort().ok_or(())?;
    let request = timer_exec.CreateIORequest(port).ok_or(())?;
    let request = timer_exec.OpenDevice(sys::timer::Unit::EClock, request).map_err(|_| ())?;
    let timer = request.device();
    let mut clock = sys::types::EClockVal { ev_hi: 0, ev_lo: 0 };
    let mut now = || {
        let hz = timer.ReadEClock(&mut clock);
        (hz, clock.ev_lo)
    };
    let mut screen = intuition.temporary_screen(display, 720, 480, depth).map_err(|_| ())?;
    let mut pixels = screen.pixels(&graphics, &picasso).ok_or(())?;
    if depth == 16 && (!pixels.set_rgb32(0xb6, !0, !0, !0)
        || !pixels.set_rgb32(0x29, 0, 0, 0)) { return Err(()); }
    writeln!(out, "BARRY_GEOMETRY_CHECK depth={depth} mode={display:08x}").map_err(|_| ())?;

    let mut expected = buffer::<u16>(PIXELS)?;
    let mut read8 = buffer::<u8>(if depth == 8 { PIXELS } else { 0 })?;
    let mut read16 = buffer::<u16>(if depth == 16 { PIXELS } else { 0 })?;
    let bits = if depth == 8 { 255 } else { 65535 };
    let fg = if depth == 8 { 0xb6 } else { 65535 };
    let bg = if depth == 8 { 0x29 } else { 0 };
    let mut hash = 2_166_136_261u32;
    let mut pattern_ticks = 0u32;
    let mut line_ticks = 0u32;
    let mut pattern_cases = 0u32;
    let mut line_cases = 0u32;
    let mut hz = 0u32;
    if !prepare(&mut pixels, &mut expected, &mut read8, depth)
        || !verify(&mut pixels, &expected, &mut read8, &mut read16, depth,
            "initial", 0, &mut hash, out)
    { return Err(()); }

    const MODES: [u8; 6] = [0, 1, 2, 4, 5, 6];
    const MASKS: [u8; 4] = [0, 1, 0x55, 255];
    const POSITIONS: [(usize, usize); 4] = [(3, 3), (4, 4), (10, 6), (18, 10)];
    const ENDS: [(i32, i32); 17] = [
        (31, 7), (7, 31), (-7, 31), (-31, 7), (-31, -7), (-7, -31),
        (7, -31), (31, -7), (31, 0), (0, 31), (-31, 0), (0, -31),
        (31, 31), (-31, 31), (-31, -31), (31, -31), (0, 0),
    ];
    const LINE_PATTERNS: [u16; 3] = [0, 0xffff, 0xa35c];
    let words = area_words();
    for size in 0..4u8 {
        for &(left, top) in &POSITIONS {
            for &mode in &MODES {
                for &mask_index in if depth == 8 { &MASKS[..] } else { &MASKS[..1] } {
                    let mask = if depth == 8 { mask_index as u16 } else { 65535 };
                    if !prepare(&mut pixels, &mut expected, &mut read8, depth) { return Err(()); }
                    pixels.set_write_mask(if depth == 8 { mask_index } else { 255 });
                    if !pixels.set_draw_mode(mode) || !pixels.set_area_pattern(&AREA_PATTERN, size)
                        || !oracle::pattern(&mut expected, left, top, 35, 19,
                            &words, size, mode, mask, bits, fg, bg)
                    { return Err(()); }
                    let (_, begin) = now();
                    if !pixels.fill_graphics_rect((oracle::ORIGIN_X + left) as u16,
                        (oracle::ORIGIN_Y + top) as u16, 35, 19) { return Err(()); }
                    pixels.wait_blit();
                    let (frequency, end) = now();
                    hz = frequency;
                    pattern_ticks = pattern_ticks.wrapping_add(end.wrapping_sub(begin));
                    if !verify(&mut pixels, &expected, &mut read8, &mut read16, depth,
                        "pattern", pattern_cases, &mut hash, out) { return Err(()); }
                    pattern_cases += 1;
                }
            }
        }
    }
    for &(dx, dy) in &ENDS {
        for &line_pattern in &LINE_PATTERNS {
            for &mode in &MODES {
                for &mask_index in if depth == 8 { &MASKS[..] } else { &MASKS[..1] } {
                    let mask = if depth == 8 { mask_index as u16 } else { 65535 };
                    if !prepare(&mut pixels, &mut expected, &mut read8, depth) { return Err(()); }
                    pixels.set_write_mask(if depth == 8 { mask_index } else { 255 });
                    if !pixels.set_draw_mode(mode) { return Err(()); }
                    pixels.set_line_pattern(line_pattern);
                    if !oracle::line(&mut expected, 36, 36, 36 + dx, 36 + dy,
                        line_pattern, mode, mask, bits, fg, bg)
                        || !pixels.move_to((oracle::ORIGIN_X + 36) as u16,
                            (oracle::ORIGIN_Y + 36) as u16)
                    { return Err(()); }
                    let (_, begin) = now();
                    if !pixels.draw_to((oracle::ORIGIN_X as i32 + 36 + dx) as u16,
                        (oracle::ORIGIN_Y as i32 + 36 + dy) as u16) { return Err(()); }
                    pixels.wait_blit();
                    let (frequency, end) = now();
                    hz = frequency;
                    line_ticks = line_ticks.wrapping_add(end.wrapping_sub(begin));
                    if !verify(&mut pixels, &expected, &mut read8, &mut read16, depth,
                        "line", line_cases, &mut hash, out) { return Err(()); }
                    line_cases += 1;
                }
            }
        }
    }
    writeln!(out,
        "PASS_BARRY_GEOMETRY depth={depth} pattern_cases={pattern_cases} line_cases={line_cases} pattern_ticks={pattern_ticks} line_ticks={line_ticks} hz={hz} pixel_hash={hash:08x}"
    ).map_err(|_| ())?;
    Ok(())
}

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Dos, parse_command_bytes};
    let Some(dos) = Dos::open(37) else { return 20; };
    let mut out = dos.stdout();
    let args = parse_command_bytes(dos.args());
    let depth = if args.is_empty() || args[0] == b"8" { 8 }
        else if args[0] == b"16" { 16 }
        else {
            let _ = writeln!(out, "FAIL_BARRY_GEOMETRY depth must be 8 or 16");
            return 20;
        };
    if run_depth(depth, &mut out).is_ok() { 0 } else { 20 }
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());

#[cfg(not(target_os = "amigaos"))]
fn main() {}
