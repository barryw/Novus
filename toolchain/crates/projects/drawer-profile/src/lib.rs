#![forbid(unsafe_code)]
#![cfg_attr(target_os = "amigaos", feature(amigaos_ext))]

const MAX_ICONS: usize = 64;
const NAME_BYTES: usize = 108;
const BUFFER_BYTES: usize = 16_384;
const MIRROR_LIMIT: u32 = 512 * 1024;
const DRAW_REPEATS: u16 = 4;
const PIXEL_REPEATS: u16 = 128;
const STAGES: [&str; 7] = [
    "RAM_DECODE", "LAYOUT", "DRAW_FIRST", "DRAW_REPEAT", "DRAW_LABEL", "TEXT", "FREE",
];
const DISPATCH_NAMES: [&str; 14] = [
    "fill", "fill_hw", "copy", "copy_hw", "template_cpu", "p2c_cpu", "p2d_cpu",
    "pattern_cpu", "line_cpu", "invert_cpu", "wait", "template_hw", "invert_hw",
    "barry_rejects",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode { Workbench, Aga, Rtg8, Rtg16, Cpu, Rtg8Cpu, Rtg16Cpu }

impl Mode {
    fn parse(value: Option<&str>) -> Self {
        match value {
            Some("AGA") => Self::Aga,
            Some("RTG8") => Self::Rtg8,
            Some("RTG16") => Self::Rtg16,
            Some("CPU") => Self::Cpu,
            Some("RTG8CPU") => Self::Rtg8Cpu,
            Some("RTG16CPU") => Self::Rtg16Cpu,
            _ => Self::Workbench,
        }
    }

    fn private(self) -> bool { matches!(self, Self::Aga | Self::Rtg8 | Self::Rtg16 | Self::Rtg8Cpu | Self::Rtg16Cpu) }
    fn rtg(self) -> bool { matches!(self, Self::Rtg8 | Self::Rtg16 | Self::Rtg8Cpu | Self::Rtg16Cpu) }
    fn cpu_only(self) -> bool { matches!(self, Self::Cpu | Self::Rtg8Cpu | Self::Rtg16Cpu) }
    fn depth(self) -> u8 { if matches!(self, Self::Rtg16 | Self::Rtg16Cpu) { 16 } else { 8 } }
    fn name(self) -> &'static str { if self == Self::Aga { "AGA" } else if self.rtg() { "RTG" } else { "WORKBENCH" } }
}

fn info_basename(name: &[u8]) -> Option<&[u8]> {
    (name.len() > 5 && name[name.len() - 5..].eq_ignore_ascii_case(b".info"))
        .then_some(&name[..name.len().saturating_sub(5)])
}

fn alu_reference() -> u32 {
    let mut value = 1u32;
    for _ in 0..65_536 {
        value = value.wrapping_add(0x12345).rotate_left(3);
    }
    value
}

#[cfg(any(test, target_os = "amigaos"))]
mod mirror;

#[cfg(target_os = "amigaos")]
mod target {
    use super::*;
    use super::mirror::{Entry, Mirror, read_infos};
    use amiga::{Exec, Graphics, Intuition, MemoryBlock, MemoryClass,
        Picasso96, PublicScreenLock, ScreenIcon, ScreenWindow, TemporaryScreen,
        WindowBuilder, icon::Icon, miggy_profile::Profile, sys};
    use std::{env, ffi::{CString, OsString}, fs,
        os::amigaos::ffi::{OsStrExt, OsStringExt}, path::Path};

    fn enumerate(directory: &Path) -> Result<(Vec<Entry>, u32), String> {
        let mut entries = Vec::new();
        entries.try_reserve_exact(MAX_ICONS).map_err(|_| "no memory for icon entries")?;
        let mut all = 0u32;
        for item in fs::read_dir(directory).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            all = all.checked_add(1).ok_or("entry count overflow")?;
            if !item.file_type().map_err(|e| e.to_string())?.is_file() { continue; }
            let name = item.file_name();
            let Some(base) = info_basename(name.as_bytes()) else { continue; };
            if entries.len() == MAX_ICONS || base.len() >= NAME_BYTES {
                return Err("too many or too-long icon names".into());
            }
            let size = item.metadata().map_err(|e| e.to_string())?.len();
            if size > i32::MAX as u64 { return Err("icon file too large".into()); }
            let base_name = OsString::from_vec(base.to_vec());
            entries.push(Entry { base: base_name, info: item.path(), size: size as u32 });
        }
        Ok((entries, all))
    }

    enum Screen<'i, 'e> { Public(PublicScreenLock<'i, 'e>), Private(TemporaryScreen<'i, 'e>) }

    impl Screen<'_, '_> {
        fn size(&self) -> (u16, u16) {
            match self { Self::Public(screen) => screen.size(), Self::Private(screen) => screen.size() }
        }
        fn depth(&self, graphics: &Graphics<'_>) -> u32 {
            match self { Self::Public(screen) => screen.bitmap_depth(graphics), Self::Private(screen) => screen.bitmap_depth(graphics) }
        }
        fn window<'s, 'i, 'e>(&'s self, builder: WindowBuilder<'i, 'e>) -> Result<ScreenWindow<'s, 'i, 'e>, String> {
            match self {
                Self::Public(screen) => builder.open_on_public_screen(screen),
                Self::Private(screen) => builder.open_on_temporary_screen(screen),
            }.map_err(|e| e.to_string())
        }
        fn layout_icon<'s>(&'s self, library: &sys::icon::V44<'_>, object: sys::icon::DiskObject<'_>) -> Result<ScreenIcon<'s>, String> {
            match self {
                Self::Public(screen) => screen.layout_icon(library, object),
                Self::Private(screen) => screen.layout_icon(library, object),
            }.map_err(|e| format!("{e:?}"))
        }
    }

    struct Metrics { enumeration: u32, read: u32, stage: [u32; 7], dispatch: [[u32; 14]; 7] }
    impl Default for Metrics {
        fn default() -> Self { Self { enumeration: 0, read: 0, stage: [0; 7], dispatch: [[0; 14]; 7] } }
    }

    fn timed<T>(stage: usize, metrics: &mut Metrics, profile: Option<&Profile>,
        now: &mut impl FnMut() -> u32, operation: impl FnOnce() -> Result<T, String>) -> Result<T, String>
    {
        let before = profile.map(|profile| profile.snapshot().map(|sample| sample.words))
            .transpose().map_err(|error| format!("dispatch snapshot: {error:?}"))?;
        let start = now();
        let result = operation();
        metrics.stage[stage] = metrics.stage[stage].wrapping_add(now().wrapping_sub(start));
        if let (Some(profile), Some(before)) = (profile, before) {
            let after = profile.snapshot().map_err(|error| format!("dispatch snapshot: {error:?}"))?;
            for index in 0..14 {
                metrics.dispatch[stage][index] = metrics.dispatch[stage][index]
                    .wrapping_add(after.words[index + 2].wrapping_sub(before[index + 2]));
            }
        }
        result
    }

    fn measured<T>(counters: &mut Option<amiga::hardware::Miggy1200ProfileCounters>,
        now: &mut impl FnMut() -> u32, stage: &str, ops: usize, work: impl FnOnce() -> T,
    ) -> Result<T, String> {
        if let Some(counter) = counters {
            counter.begin().map_err(|e| format!("counter begin: {e:?}"))?;
        }
        let begin = now();
        let value = work();
        let ticks = now().wrapping_sub(begin);
        if let Some(counter) = counters {
            use std::io::{self, Write};
            let record = counter.finish().map_err(|e| format!("counter stop: {e:?}"))?;
            let mut output = io::stdout().lock();
            write!(output, "COUNTERS 0 {stage} {} {} {} {:08x}",
                record.version, record.epoch, record.sequence, record.crc32).map_err(|e| e.to_string())?;
            for word in record.words {
                write!(output, " {word:08x}").map_err(|e| e.to_string())?;
            }
            writeln!(output).map_err(|e| e.to_string())?;
        }
        println!("{stage:<14} ticks={ticks} ops={ops}");
        Ok(value)
    }

    fn cpu_probe<const COUNTERS: bool>(exec: &Exec, buffer: &mut MemoryBlock, now: &mut impl FnMut() -> u32) -> Result<(), String> {
        let mut counters = if COUNTERS {
            use amiga::hardware::{Miggy1200ProfileCounters, ProfileError};
            let counter = Miggy1200ProfileCounters::attach(exec).map_err(|error| {
                if matches!(error, ProfileError::Card | ProfileError::Unavailable) {
                    println!("FAIL_COUNTERS unavailable");
                }
                format!("counter attach: {error:?}")
            })?;
            Some(counter)
        } else { None };
        if COUNTERS {
            measured(&mut counters, now, "MARKER_CONTROL", 1, || ())?;
        }
        let value = measured(&mut counters, now, "CPU_ALU", 65_536, amiga::hardware::cpu_alu_probe)?;
        if value != alu_reference() { return Err("CPU ALU result mismatch".into()); }
        let mut words = buffer.volatile_words().ok_or("unaligned Fast memory")?;
        if words.len() != BUFFER_BYTES / 4 { return Err("wrong Fast memory size".into()); }
        let mut reference = 0u32;
        words.for_each_write(|index| {
            let value = (index as u32).wrapping_mul(0x9e37_79b9);
            reference = reference.wrapping_add(value);
            value
        });
        let mut sum = 0u32;
        measured(&mut counters, now, "FAST_READ_1M", BUFFER_BYTES * 64, || {
            for _ in 0..64 {
                words.for_each_read(|_, value| { sum = sum.wrapping_add(value); });
            }
        })?;
        if sum != reference.wrapping_mul(64) { return Err("Fast memory read mismatch".into()); }
        measured(&mut counters, now, "FAST_WRITE_1M", BUFFER_BYTES * 64, || {
            for pass in 0..64u32 {
                words.for_each_write(|index| index as u32 ^ pass);
            }
        })?;
        let mut verified = true;
        words.for_each_read(|index, value| { verified &= value == index as u32 ^ 63; });
        if !verified { return Err("Fast memory write mismatch".into()); }
        println!("PASS_CPU");
        Ok(())
    }

    fn icons<'s>(mirror: &Mirror, entries: &[Entry], screen: &'s Screen<'_, '_>,
        window: &mut ScreenWindow<'s, '_, '_>, graphics: &Graphics<'_>, library: &Icon,
        profile: Option<&Profile>, metrics: &mut Metrics, now: &mut impl FnMut() -> u32) -> Result<(), String>
    {
        let v44 = library.v44().ok_or("icon.library V44 unavailable")?;
        for entry in entries {
            let icon_path = mirror.root.join(&entry.base);
            let icon_path = CString::new(icon_path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
            let label = CString::new(entry.base.as_bytes()).map_err(|e| e.to_string())?;
            let object = timed(0, metrics, profile, now, ||
                sys::icon::DiskObject::read_unmapped(&v44, &icon_path).ok_or_else(|| "GetIconTagList failed".into()))?;
            let icon = timed(1, metrics, profile, now, || screen.layout_icon(&v44, object))?;
            timed(2, metrics, profile, now, ||
                icon.draw_repeated(graphics, window, None, 30, 35, false, true, 1)
                    .then_some(()).ok_or_else(|| "first icon draw failed".into()))?;
            timed(3, metrics, profile, now, ||
                icon.draw_repeated(graphics, window, None, 30, 35, false, true, DRAW_REPEATS)
                    .then_some(()).ok_or_else(|| "repeat icon draw failed".into()))?;
            timed(4, metrics, profile, now, ||
                icon.draw_repeated(graphics, window, Some(&label), 30, 35, false, true, 1)
                    .then_some(()).ok_or_else(|| "label icon draw failed".into()))?;
            {
                let mut canvas = window.canvas(graphics);
                canvas.set_pen(1);
                canvas.set_background_pen(0);
                if !canvas.set_draw_mode(0) { return Err("JAM1 unavailable".into()); }
                timed(5, metrics, profile, now, || {
                    for _ in 0..DRAW_REPEATS { canvas.text(200, 70, entry.base.as_bytes()); }
                    graphics.wait_blit();
                    Ok(())
                })?;
            }
            timed(6, metrics, profile, now, || { drop(icon); Ok(()) })?;
        }
        Ok(())
    }

    fn metric(name: &str, ticks: u32, operations: usize) {
        println!("{name:<14} ticks={ticks} ops={operations}");
    }

    fn report(pass: usize, all: u32, entries: usize, bytes: u32, metrics: &Metrics, dispatch: bool) {
        println!("PASS {pass} entries={all} icons={entries} bytes={bytes}");
        metric("ENUM", metrics.enumeration, all as usize);
        metric("INFO_READ", metrics.read, entries);
        for (index, name) in STAGES.iter().enumerate() {
            metric(name, metrics.stage[index], entries * if index == 3 || index == 5 { DRAW_REPEATS as usize } else { 1 });
        }
        if dispatch {
            for (stage, name) in STAGES.iter().enumerate() {
                print!("DISPATCH {name}");
                for (index, label) in DISPATCH_NAMES.iter().enumerate() {
                    print!(" {label}={}", metrics.dispatch[stage][index]);
                }
                println!();
            }
        }
    }

    fn rtg_mode(p96: &Picasso96, depth: u8) -> Result<u32, String> {
        let format = if depth == 8 { Picasso96::RGB_FORMAT_CLUT } else { Picasso96::RGB_FORMAT_R5G6B5 };
        let mut selected = None;
        p96.visit_modes(|mode| {
            if mode.board_name.to_bytes() == b"Miggy1200" && mode.rgb_format == format
                && mode.dimensions_complete && mode.max_depth == u16::from(depth)
                && mode.width == 720 && mode.height == 480
            { selected = Some(mode.id); false } else { true }
        }).map_err(|e| format!("mode inventory: {e:?}"))?;
        selected.ok_or_else(|| format!("no advertised RTG depth {depth}"))
    }

    pub fn run<const COUNTERS: bool>() -> Result<(), String> {
        let mut args = env::args_os().skip(1);
        let directory_arg = args.next().unwrap_or_else(|| OsString::from("SYS:Prefs"));
        let directory = Path::new(&directory_arg);
        let mode = Mode::parse(args.next().as_deref().and_then(|s| s.to_str()));
        let exec = Exec::attach().map_err(|e| e.to_string())?;
        let graphics = Graphics::open(&exec).map_err(|e| e.to_string())?;
        let intuition = Intuition::open(&exec).map_err(|e| e.to_string())?;
        let library = Icon::open(44).map_err(|e| format!("icon.library: {e:?}"))?;
        let timer_exec = sys::Exec::open(37).map_err(|e| format!("timer Exec: {e:?}"))?;
        let port = timer_exec.CreateMsgPort().ok_or("timer port unavailable")?;
        let request = timer_exec.CreateIORequest(port).ok_or("timer request unavailable")?;
        let request = timer_exec.OpenDevice(sys::timer::Unit::VBlank, request)
            .map_err(|e| format!("timer.device: {e:?}"))?;
        let timer = request.device();
        let mut clock = sys::types::EClockVal { ev_hi: 0, ev_lo: 0 };
        let frequency = timer.ReadEClock(&mut clock);
        let mut now = || { timer.ReadEClock(&mut clock); clock.ev_lo };

        let public = intuition.lock_public_screen(c"Workbench").ok_or("Workbench screen unavailable")?;
        let p96 = if mode.rtg() { Some(Picasso96::open().map_err(|e| format!("P96: {e:?}"))?) } else { None };
        let screen = if mode.private() {
            let mut colors = vec![[0u32; 3]; usize::from(public.palette_color_count())];
            if colors.is_empty() || !public.read_palette_rgb32(&graphics, 0, &mut colors) {
                return Err("Workbench palette unavailable".into());
            }
            drop(public);
            let depth = mode.depth();
            let (display, width, height) = if mode == Mode::Aga {
                (sys::types::PAL_MONITOR_ID | sys::types::HIRES_KEY, 640, 256)
            } else { (rtg_mode(p96.as_ref().ok_or("P96 unavailable")?, depth)?, 720, 480) };
            let owned = intuition.temporary_screen_with_palette(display, width, height, depth, &colors)
                .map_err(|e| format!("screen {display:08x}: {e}"))?;
            owned.to_front();
            Screen::Private(owned)
        } else { Screen::Public(public) };
        let depth = screen.depth(&graphics);
        if depth == 0 || (mode == Mode::Aga && depth != 8) || (mode.rtg() && depth != u32::from(mode.depth())) {
            return Err(format!("wrong screen depth {depth}"));
        }
        let (width, height) = screen.size();
        let window = intuition.window("Miggy1200 drawer profiler")
            .size(if width < 640 { width.saturating_sub(20) } else { 620 },
                  if height < 400 { height.saturating_sub(40) } else { 360 })
            .position(10, 30).simple_refresh();
        let mut window = screen.window(window)?;
        let mut buffer = MemoryBlock::new(BUFFER_BYTES, MemoryClass::Fast).ok_or("Fast buffer unavailable")?;
        let device = exec.resident_info(c"scsi.device", true);
        println!("DEVICE {}.{}", device.map_or(0, |d| d.version), device.map_or(0, |d| d.revision));
        println!("DRAWER {} DEPTH {depth} E_FREQ {frequency}", directory.display());
        let icon_version = exec.resident_info(c"icon.library", false).ok_or("icon resident missing")?;
        println!("SCREEN {} {}x{} ICON {}.{}", mode.name(), width, height,
            icon_version.version, icon_version.revision);

        cpu_probe::<COUNTERS>(&exec, &mut buffer, &mut now)?;
        if mode.cpu_only() { return Ok(()); }
        let profile = Profile::open().ok();
        if let Some(profile) = profile.as_ref() {
            println!("BARRY_DISPATCH enabled");
            if profile.version_revision().1 == 107 { println!("BARRY_PLANAR_COUNTERS unavailable"); }
        }
        let mut mirror = None;
        for pass in 0..3 {
            let mut metrics = Metrics::default();
            let start = now();
            let (entries, all) = enumerate(directory)?;
            metrics.enumeration = now().wrapping_sub(start);
            if entries.is_empty() { return Err("no .info files".into()); }
            let start = now();
            let mut bytes = read_infos(&entries, &mut buffer, None)?;
            metrics.read = now().wrapping_sub(start);
            if bytes > MIRROR_LIMIT { return Err("RAM mirror limit exceeded".into()); }
            if mirror.is_none() {
                let mut created = Mirror::create(Path::new("RAM:"), now())?;
                bytes = read_infos(&entries, &mut buffer, Some(&mut created))?;
                mirror = Some(created);
            }
            icons(mirror.as_ref().ok_or("mirror missing")?, &entries, &screen, &mut window,
                &graphics, &library, profile.as_ref(), &mut metrics, &mut now)?;
            report(pass, all, entries.len(), bytes, &metrics, profile.is_some());
        }
        {
            let mut canvas = window.canvas(&graphics);
            canvas.set_pen(1);
            if !canvas.set_draw_mode(0) { return Err("JAM1 unavailable".into()); }
            let start = now();
            for _ in 0..PIXEL_REPEATS { canvas.fill_rect(20, 90, 128, 32); }
            graphics.wait_blit();
            metric("FILL_128x32", now().wrapping_sub(start), PIXEL_REPEATS as usize);
            let start = now();
            if !canvas.copy_rect_repeated(20, 90, 220, 140, 128, 32, PIXEL_REPEATS) {
                return Err("layered copy failed".into());
            }
            metric("COPY_128x32", now().wrapping_sub(start), PIXEL_REPEATS as usize);
        }
        if let Some(mirror) = mirror { mirror.close().map_err(|error| error.to_string())?; }
        println!("PASS_PROFILE");
        Ok(())
    }
}

#[cfg(target_os = "amigaos")]
pub fn run<const COUNTERS: bool>() {
    if let Err(error) = target::run::<COUNTERS>() {
        println!("FAIL_PROFILE {error}");
        std::process::exit(20);
    }
}

#[cfg(not(target_os = "amigaos"))]
pub fn run<const COUNTERS: bool>() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_mode_and_info_name_contract() {
        assert_eq!(Mode::parse(None), Mode::Workbench);
        assert_eq!(Mode::parse(Some("RTG8CPU")), Mode::Rtg8Cpu);
        assert_eq!(Mode::parse(Some("RTG16")), Mode::Rtg16);
        assert_eq!(Mode::parse(Some("other")), Mode::Workbench);
        assert_eq!(info_basename(b"Drawer.Info"), Some(&b"Drawer"[..]));
        assert_eq!(info_basename(b".info"), None);
        assert_eq!(info_basename(b"Drawer.info.bak"), None);
        assert_eq!(alu_reference(), 1);
    }
}
