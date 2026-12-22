#![cfg_attr(target_os = "amigaos", no_std)]
#![forbid(unsafe_code)]

#[cfg(any(test, target_os = "amigaos"))]
mod oracle;

#[cfg(target_os = "amigaos")]
use amiga::{Exec, Graphics, Intuition, Picasso96, PrivatePixels, MemoryBlock, MemoryClass, miggy_profile, sys};
#[cfg(target_os = "amigaos")]
use core::fmt::Write;
#[cfg(target_os = "amigaos")]
extern crate alloc;
#[cfg(target_os = "amigaos")]
use alloc::vec::Vec;

#[cfg(target_os = "amigaos")]
fn prepare(
    pixels: &mut PrivatePixels<'_>, original: &[u16; oracle::PIXELS],
    expected: &mut [u16; oracle::PIXELS], upload8: &[u8; oracle::PIXELS], depth: u8,
) -> bool {
    expected.copy_from_slice(original);
    pixels.set_write_mask(255);
    if !pixels.set_draw_mode(0) { return false; }
    let uploaded = if depth == 8 {
        pixels.write_indexed_pixels(32, 48, 40, 12, upload8)
    } else {
        pixels.write_rgb565_pixels(32, 48, 40, 12, original)
    };
    pixels.set_pens(0xb6, 0x29);
    uploaded
}

#[cfg(target_os = "amigaos")]
fn verify(
    pixels: &mut PrivatePixels<'_>, expected: &[u16; oracle::PIXELS],
    read16: &mut [u16; oracle::PIXELS], depth: u8, stage: &str, case: u32,
    out: &mut impl Write,
) -> bool {
    pixels.wait_blit();
    if depth == 16 {
        read16.fill(0xa5a5);
        if !pixels.read_rgb565_pixels(32, 48, 40, 12, read16) { return false; }
    }
    for index in 0..oracle::PIXELS {
        let got = if depth == 8 {
            match pixels.read_pen(32 + (index % 40) as u16, 48 + (index / 40) as u16) {
                Some(value) => u32::from(value),
                None => return false,
            }
        } else { u32::from(read16[index]) };
        if got != u32::from(expected[index]) {
            let _ = writeln!(out, "FAIL_BARRY stage={stage} case={case} x={} y={} got={got} expected={}",
                index % 40, index / 40, expected[index]);
            return false;
        }
    }
    true
}

#[cfg(target_os = "amigaos")]
fn dispatch_start(profile: &Option<miggy_profile::Profile>) -> Option<miggy_profile::Snapshot> {
    profile.as_ref()?.snapshot().ok()
}

#[cfg(target_os = "amigaos")]
fn dispatch_end(profile: &Option<miggy_profile::Profile>, before: Option<miggy_profile::Snapshot>, stage: &str, out: &mut impl Write) {
    let (Some(before), Some(profile)) = (before, profile) else { return; };
    let Ok(after) = profile.snapshot() else { return; };
    let delta = |index: usize| after.words[index].wrapping_sub(before.words[index]);
    let _ = writeln!(out, "DISPATCH {stage} fill={} hw_fill={} cpu_template={} hw_template={} cpu_invert={} hw_invert={} rejected={}",
        delta(2), delta(3), delta(6), delta(13), delta(11), delta(14), delta(15));
}

#[cfg(target_os = "amigaos")]
fn run_depth(depth: u8, mut clock: Option<&mut dyn FnMut() -> (u32, u32)>, out: &mut impl Write) -> Result<(), ()> {
    let mut unavailable = |_| { let _ = writeln!(out, "FAIL_BARRY required-library-unavailable"); };
    let exec = Exec::attach().map_err(&mut unavailable)?;
    let graphics = Graphics::open(&exec).map_err(&mut unavailable)?;
    let intuition = Intuition::open(&exec).map_err(&mut unavailable)?;
    let picasso = Picasso96::open().map_err(unavailable)?;
    let format = if depth == 8 { sys::p96::RGBFB_CLUT } else { sys::p96::RGBFB_R5G6B5 };
    let mut selected = None;
    let mut fallback = None;
    picasso.visit_modes(|mode| {
        if mode.board_name.to_bytes() != b"Miggy1200" || mode.rgb_format != format
            || !mode.dimensions_complete || mode.max_depth != u16::from(depth)
        { return true; }
        if mode.width == 720 && mode.height == 480 {
            selected = Some((mode.id, 720, 480));
            return false;
        }
        if depth == 16 && fallback.is_none() && (320..=i32::from(i16::MAX)).contains(&mode.width)
            && (200..=i32::from(i16::MAX)).contains(&mode.height) {
            fallback = Some((mode.id, mode.width as u16, mode.height as u16));
        }
        true
    }).map_err(|_| ())?;
    let Some((display, width, height)) = selected.or(fallback) else {
        let _ = writeln!(out, "FAIL_BARRY no-advertised-mode depth={depth}");
        return Err(());
    };
    let mut screen = intuition.temporary_screen(display, width, height, depth).map_err(|_| {
        let _ = writeln!(out, "FAIL_BARRY screen-open mode={display:08x}");
    })?;
    let mut pixels = screen.pixels(&graphics, &picasso).ok_or(())?;
    if depth == 16 && (!pixels.set_rgb32(0, 0, 0, 0)
        || !pixels.set_rgb32(0xb6, !0, !0, !0)
        || !pixels.set_rgb32(0x29, 0, 0, 0)) { return Err(()); }

    let mut original = [0u16; oracle::PIXELS];
    let mut expected = [0u16; oracle::PIXELS];
    let mut upload8 = [0u8; oracle::PIXELS];
    let mut read16 = [0u16; oracle::PIXELS];
    oracle::original(depth, &mut original);
    for (byte, pixel) in upload8.iter_mut().zip(&original) { *byte = *pixel as u8; }
    if !prepare(&mut pixels, &original, &mut expected, &upload8, depth)
        || !verify(&mut pixels, &expected, &mut read16, depth, "initial", 0, out)
    { return Err(()); }
    writeln!(out, "BARRY_CHECK mode={display:08x} depth={depth}").map_err(|_| ())?;
    if clock.is_none() { writeln!(out, "BARRY_CHECK_ROLE correctness_only=1 benchmark=0").map_err(|_| ())?; }
    writeln!(out, "SCREEN width={width} height={height}").map_err(|_| ())?;

    let profile = miggy_profile::Profile::open().ok();
    let abi = profile.as_ref().and_then(|p| p.snapshot().ok()).map_or(0, |s| s.words[1] >> 16);
    writeln!(out, "PROFILE ABI={abi}").map_err(|_| ())?;
    let before_pixels = dispatch_start(&profile);
    let masks = if depth == 16 { [255; 4] } else { [0, 1, 0x55, 255] };
    let modes = [0u8, 1, 2, 4, 5, 6];
    let offsets = [0u8, 1, 7, 8];
    let mut cases = 0u32;

    for i in 0..4 {
        for &mask in &masks {
            let width = if i == 0 { 1 } else if i == 1 { 2 } else { 17 };
            if !prepare(&mut pixels, &original, &mut expected, &upload8, depth) { return Err(()); }
            pixels.set_pens(0xb6, 0x29);
            pixels.set_write_mask(mask);
            oracle::fill(&mut expected, depth, i, width, mask);
            if !pixels.fill_graphics_rect(32 + i as u16, 51, width as u16, 5)
                || !verify(&mut pixels, &expected, &mut read16, depth, "fill", cases, out)
            { return Err(()); }
            cases += 1;
        }
    }
    for i in 0..4 {
        for &mask in &masks {
            if !prepare(&mut pixels, &original, &mut expected, &upload8, depth) { return Err(()); }
            if !pixels.set_draw_mode(2) { return Err(()); }
            pixels.set_write_mask(mask);
            oracle::invert(&mut expected, depth, i, mask);
            if !pixels.fill_graphics_rect(32 + i as u16, 51, 17, 5)
                || !verify(&mut pixels, &expected, &mut read16, depth, "invert", cases, out)
            { return Err(()); }
            cases += 1;
        }
    }
    for fast in [false, true] {
        let class = if fast { MemoryClass::Fast } else { MemoryClass::Chip };
        let mut source = MemoryBlock::new(32, class).ok_or(())?;
        for (index, byte) in source.iter_mut().enumerate() { *byte = (index * 73 + 0x35) as u8; }
        for &mode in &modes {
            for &offset in &offsets {
                for mask_case in [0x55u8, 255] {
                    let mask = if depth == 16 { 255 } else { mask_case };
                    if !prepare(&mut pixels, &original, &mut expected, &upload8, depth)
                        || !pixels.set_draw_mode(mode) { return Err(()); }
                    pixels.set_pens(0xb6, 0x29);
                    pixels.set_write_mask(mask);
                    oracle::template(&mut expected, &source, depth, usize::from(offset), mode, mask_case);
                    if !pixels.probe_template_source_reuse(&mut source, offset, 4, 35, 51, 17, 5) { return Err(()); }
                    let stage = if fast { "template-fast" } else { "template-chip" };
                    if !verify(&mut pixels, &expected, &mut read16, depth, stage, cases, out) { return Err(()); }
                    cases += 1;
                }
            }
        }
        pixels.wait_blit();
    }
    dispatch_end(&profile, before_pixels, "PIXELS", out);

    pixels.set_write_mask(255);
    if !pixels.set_draw_mode(0) { return Err(()); }
    pixels.set_pens(0xb6, 0x29);
    if let Some(now) = clock.as_mut() {
        let before_fill = dispatch_start(&profile);
        let (_, begin) = now();
        for _ in 0..128 {
            if !pixels.fill_graphics_rect(33, 90, 17, 32) { return Err(()); }
            pixels.wait_blit();
        }
        let (hz, end) = now();
        writeln!(out, "ODD_FILL ticks={} ops=128 hz={hz}", end.wrapping_sub(begin)).map_err(|_| ())?;
        dispatch_end(&profile, before_fill, "ODD_FILL", out);
    }

    pixels.set_pens(0, 0x29);
    if !pixels.fill_graphics_rect(16, 64, 240, 25) { return Err(()); }
    pixels.wait_blit();
    pixels.set_pens(0xb6, 0x29);
    let before_text = dispatch_start(&profile);
    let mut text = pixels.prepare_text(b"Barry accelerator text").ok_or(())?;
    if let Some(now) = clock {
        let (_, begin) = now();
        for _ in 0..128 {
            if !text.draw_at(20, 80) { return Err(()); }
        }
        let (hz, end) = now();
        writeln!(out, "TEXT ticks={} ops=128 hz={hz}", end.wrapping_sub(begin)).map_err(|_| ())?;
    } else {
        if !text.draw_at(20, 80) { return Err(()); }
        writeln!(out, "TEXT_CORRECTNESS draws=1").map_err(|_| ())?;
    }
    drop(text);
    dispatch_end(&profile, before_text, "TEXT", out);

    let mut lit = 0u32;
    let mut hash = 2_166_136_261u32;
    if depth == 16 {
        let mut readback = Vec::new();
        readback.try_reserve_exact(6000).map_err(|_| ())?;
        readback.resize(6000, 0u16);
        if !pixels.read_rgb565_pixels(16, 64, 240, 25, &mut readback) { return Err(()); }
        for &value in &readback {
            if value != 0 { lit += 1; }
            hash = (hash ^ u32::from(value)).wrapping_mul(16_777_619);
        }
    } else {
        for y in 64..=88 {
            for x in 16..=255 {
                let value = u32::from(pixels.read_pen(x, y).ok_or(())?);
                if value != 0 { lit += 1; }
                hash = (hash ^ value).wrapping_mul(16_777_619);
            }
        }
    }
    if lit == 0 || lit == 6000 { return Err(()); }
    writeln!(out, "TEXT_PIXELS hash={hash:08x} lit={lit} samples=6000").map_err(|_| ())?;
    writeln!(out, "PASS_BARRY_CHECK cases={cases}").map_err(|_| ())?;
    Ok(())
}

#[cfg(target_os = "amigaos")]
pub fn run<const DEPTH: u8, const TIMED: bool>() -> i32 {
    let Some(dos) = amiga::Dos::open(37) else { return 20; };
    let mut out = dos.stdout();
    let result = if TIMED {
        run_timed(DEPTH, &mut out)
    } else {
        run_depth(DEPTH, None, &mut out)
    };
    if result.is_ok() { 0 } else { 20 }
}

#[cfg(target_os = "amigaos")]
fn run_timed(depth: u8, out: &mut impl Write) -> Result<(), ()> {
    let mut unavailable = || { let _ = writeln!(out, "FAIL_BARRY required-library-unavailable"); };
    let timer_exec = sys::Exec::open(37).map_err(|_| unavailable())?;
    let port = timer_exec.CreateMsgPort().ok_or_else(&mut unavailable)?;
    let request = timer_exec.CreateIORequest(port).ok_or_else(&mut unavailable)?;
    let request = timer_exec.OpenDevice(sys::timer::Unit::EClock, request).map_err(|_| unavailable())?;
    let timer = request.device();
    let mut clock = sys::types::EClockVal { ev_hi: 0, ev_lo: 0 };
    let mut now = || {
        let hz = timer.ReadEClock(&mut clock);
        (hz, clock.ev_lo)
    };

    run_depth(depth, Some(&mut now), out)
}
