#![cfg_attr(target_os = "amigaos", no_std)]
#![cfg_attr(target_os = "amigaos", no_main)]
#![forbid(unsafe_code)]

mod oracle;

#[cfg(target_os = "amigaos")]
extern crate alloc;

#[cfg(target_os = "amigaos")]
use alloc::vec::Vec;
#[cfg(target_os = "amigaos")]
use amiga::{MemoryBlock, MemoryClass, PlanarPlane, PlanarSource, PrivatePixels};
#[cfg(target_os = "amigaos")]
use core::fmt::Write;

#[cfg(target_os = "amigaos")]
struct Work {
    depth: u8,
    expected: Vec<u16>,
    read8: Vec<u8>,
    read16: Vec<u16>,
    colors: Vec<[u32; 3]>,
    ticks: u32,
    hz: u32,
    cases: u32,
    hash: u32,
}

#[cfg(target_os = "amigaos")]
impl Work {
    fn new(depth: u8) -> Result<Self, ()> {
        fn buffer<T: Clone + Default>(count: usize) -> Result<Vec<T>, ()> {
            let mut data = Vec::new();
            data.try_reserve_exact(count).map_err(|_| ())?;
            data.resize(count, T::default());
            Ok(data)
        }
        Ok(Self {
            depth,
            expected: buffer(oracle::PIXELS)?,
            read8: buffer(if depth == 8 { oracle::PIXELS } else { 0 })?,
            read16: buffer(if depth == 16 { oracle::PIXELS } else { 0 })?,
            colors: buffer(256)?,
            ticks: 0, hz: 0, cases: 0, hash: 2_166_136_261,
        })
    }

    fn pen(&self, index: u8) -> u16 {
        if self.depth == 8 { return u16::from(index); }
        let [red, green, blue] = self.colors[usize::from(index)];
        ((red >> 27) << 11 | (green >> 26) << 5 | blue >> 27) as u16
    }

    fn draw_case(
        &mut self, pixels: &mut PrivatePixels<'_>, source: &PlanarSource<'_>,
        variant: usize, sx: usize, left: usize, width: usize, term: u8, mask: u8,
        now: &mut impl FnMut() -> (u32, u32), out: &mut impl Write,
    ) -> bool {
        for index in 0..oracle::PIXELS {
            let value = if self.depth == 8 {
                ((index * 17 + 0x29) & 255) as u16
            } else { ((index * 0x137) ^ 0x5a39) as u16 };
            self.expected[index] = value;
            if self.depth == 8 { self.read8[index] = value as u8; }
        }
        pixels.set_write_mask(255);
        let uploaded = if self.depth == 8 {
            pixels.write_indexed_pixels(32, 48, 40, 12, &self.read8)
        } else { pixels.write_rgb565_pixels(32, 48, 40, 12, &self.expected) };
        if !uploaded { return false; }
        pixels.wait_blit();
        for y in 0..5 {
            for x in 0..width {
                let at = (y + 3) * oracle::WIDTH + x + left;
                let source = oracle::source_pixel(variant, sx + x, y + 1);
                let Some(value) = oracle::result(self.expected[at], source, term, mask,
                    self.depth, |index| self.pen(index)) else { return false; };
                self.expected[at] = value;
            }
        }
        pixels.set_write_mask(mask);
        let (_, begin) = now();
        if !pixels.blit_planar(source, sx as u16, 1, (32 + left) as u16, 51,
            width as u16, 5, term) { return false; }
        let (hz, end) = now();
        self.hz = hz;
        self.ticks = self.ticks.wrapping_add(end.wrapping_sub(begin));
        if self.depth == 8 {
            self.read8.fill(0xa5);
            if !pixels.read_indexed_pixels(32, 48, 40, 12, &mut self.read8) { return false; }
        } else {
            self.read16.fill(0xa5a5);
            if !pixels.read_rgb565_pixels(32, 48, 40, 12, &mut self.read16) { return false; }
        }
        for index in 0..oracle::PIXELS {
            let got = if self.depth == 8 { u16::from(self.read8[index]) } else { self.read16[index] };
            if got != self.expected[index] {
                let _ = writeln!(out, "FAIL_BARRY_PLANAR case={} x={} y={} term={term} mask={mask} got={got:04x} expected={:04x}",
                    self.cases, index % oracle::WIDTH, index / oracle::WIDTH, self.expected[index]);
                return false;
            }
            self.hash = (self.hash ^ u32::from(got)).wrapping_mul(16_777_619);
        }
        self.cases += 1;
        true
    }
}

#[cfg(target_os = "amigaos")]
fn run_depth(depth: u8, out: &mut impl Write) -> Result<(), ()> {
    use amiga::{Exec, Graphics, Intuition, Picasso96, sys};

    let exec = Exec::attach().map_err(|_| ())?;
    let graphics = Graphics::open(&exec).map_err(|_| ())?;
    let intuition = Intuition::open(&exec).map_err(|_| ())?;
    let picasso = Picasso96::open().map_err(|_| ())?;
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

    let format = if depth == 8 { Picasso96::RGB_FORMAT_CLUT }
        else { Picasso96::RGB_FORMAT_R5G6B5 };
    let mut display = None;
    picasso.visit_modes(|mode| {
        if mode.board_name.to_bytes() == b"Miggy1200" && mode.rgb_format == format
            && mode.dimensions_complete && mode.max_depth == u16::from(depth)
            && mode.width == 720 && mode.height == 480
        { display = Some(mode.id); false } else { true }
    }).map_err(|_| ())?;
    let Some(display) = display else {
        let _ = writeln!(out, "FAIL_BARRY_PLANAR no advertised mode depth={depth}");
        return Err(());
    };
    let mut screen = intuition.temporary_screen(display, 720, 480, depth).map_err(|_| ())?;
    let mut work = Work::new(depth)?;
    if !screen.read_palette_rgb32(&graphics, 0, &mut work.colors) {
        let _ = writeln!(out, "FAIL_BARRY_PLANAR screen/colour map unavailable");
        return Err(());
    }
    let mut pixels = screen.pixels(&graphics, &picasso).ok_or(())?;
    writeln!(out, "BARRY_PLANAR_CHECK depth={depth} mode={display:08x}").map_err(|_| ())?;

    const WIDTHS: [usize; 4] = [1, 7, 23, 33];
    const MASKS: [u8; 4] = [0, 1, 0x55, 255];
    for class in [MemoryClass::Chip, MemoryClass::Fast] {
        let mut buffers = Vec::new();
        buffers.try_reserve_exact(8).map_err(|_| ())?;
        for plane in 0..8 {
            let mut block = MemoryBlock::new(256, class).ok_or(())?;
            block.fill(0);
            for y in 0..16 {
                for x in 0..128 {
                    if ((((x * 7 + y * 13) ^ 0x5a) >> plane) & 1) != 0 {
                        block[y * 16 + x / 8] |= 0x80 >> (x & 7);
                    }
                }
            }
            buffers.push(block);
        }
        for variant in 0..3 {
            let planes = core::array::from_fn(|plane| match variant {
                1 => if plane & 1 == 0 { PlanarPlane::Zero } else { PlanarPlane::One },
                2 if plane % 3 == 0 => PlanarPlane::One,
                _ => PlanarPlane::Pixels(&buffers[plane]),
            });
            let source = PlanarSource::new(128, 16, planes).ok_or(())?;
            for sx in 0..8 {
                for &width in &WIDTHS {
                    if !work.draw_case(&mut pixels, &source, variant, sx, (sx * 3) % 7,
                        width, 12, 255, &mut now, out) { return Err(()); }
                }
            }
        }
        if class == MemoryClass::Chip {
            let source = PlanarSource::new(128, 16,
                core::array::from_fn(|plane| PlanarPlane::Pixels(&buffers[plane]))).ok_or(())?;
            for term in 0..16u8 {
                if depth == 16 && ![0, 3, 5, 10, 12, 15].contains(&term) { continue; }
                if !work.draw_case(&mut pixels, &source, 0, 3, 3, 23,
                    term, 255, &mut now, out) { return Err(()); }
            }
            if depth == 8 {
                for mask in MASKS {
                    if !work.draw_case(&mut pixels, &source, 0, 3, 3, 23,
                        12, mask, &mut now, out) { return Err(()); }
                }
            }
        }
    }
    let expected_cases = if depth == 8 { 212 } else { 198 };
    if work.cases != expected_cases { return Err(()); }
    writeln!(out, "PASS_BARRY_PLANAR depth={depth} cases={} draw_ticks={} hz={} pixel_hash={:08x}",
        work.cases, work.ticks, work.hz, work.hash).map_err(|_| ())?;
    Ok(())
}

#[cfg(target_os = "amigaos")]
fn run() -> i32 {
    use amiga::{Dos, parse_command_bytes};
    let Some(dos) = Dos::open(37) else { return 20; };
    let mut out = dos.stdout();
    let args = parse_command_bytes(dos.args());
    let depth = match args.as_slice() {
        [] => 8,
        [value] if value == b"8" => 8,
        [value] if value == b"16" => 16,
        _ => {
            let _ = writeln!(out, "FAIL_BARRY_PLANAR depth must be 8 or 16");
            return 20;
        }
    };
    match run_depth(depth, &mut out) {
        Ok(()) => 0,
        Err(()) => {
            let _ = writeln!(out, "FAIL_BARRY_PLANAR");
            20
        }
    }
}

#[cfg(target_os = "amigaos")]
amiga::compact_main!(run());

#[cfg(not(target_os = "amigaos"))]
fn main() {}
