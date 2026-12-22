//! Runtime hardware classes and custom-chip register access.
//!
//! Compiler CPU selection still controls which instructions an executable may
//! contain; runtime reports do not.

use amiga_sys::{exec, exec_base, types as t};

/// Run the fixed 65,536-iteration ADD/ROL/DBRA CPU stimulus used by
/// Miggy1200's native compiler benchmark, returning the final D0 value.
#[inline(always)]
pub fn cpu_alu_probe() -> u32 {
    let value: u32;
    // SAFETY: the loop touches only caller-saved D0/D1 and condition codes.
    unsafe {
        core::arch::asm!(
            "move.l #65535, %d1",
            "moveq #1, %d0",
            "2:",
            "add.l #0x12345, %d0",
            "rol.l #3, %d0",
            "dbra %d1, 2b",
            lateout("d0") value,
            out("d1") _,
            options(nostack),
        );
    }
    value
}

/// DMA master and bitplane enable state from the custom chip's read-only
/// `DMACONR` register: bit 1 is DMAEN, bit 0 is BPLEN.
pub fn dma_control_bits() -> u8 {
    // SAFETY: every Amiga custom chipset maps the aligned DMACONR word at $DFF002.
    (unsafe { (0x00df_f002 as *const u16).read_volatile() } >> 8 & 3) as u8
}

/// Set custom-chip color register 0 to a 12-bit RGB value.
/// This changes the current native display until the OS or Copper rewrites it.
pub fn set_custom_color_zero(rgb4: u16) {
    // SAFETY: every Amiga custom chipset maps the aligned COLOR00 word at $DFF180.
    unsafe { (0x00df_f180 as *mut u16).write_volatile(rgb4 & 0x0fff) };
}

/// Miggy1200 FPGA wheel counter mapped at custom register `$DFF1F0`.
/// Construction requires the active Miggy1200 P96 card driver.
pub struct Miggy1200WheelCounter;

impl Miggy1200WheelCounter {
    /// Attach only when Miggy1200.card is active in Exec's library list.
    pub fn attach(exec: &crate::display::Exec) -> Option<Self> {
        exec.resident_info(c"Miggy1200.card", false).map(|_| Self)
    }

    /// Read wrapping low-byte wheel position. Upper byte is hardware status.
    pub fn read(&self) -> u16 {
        // SAFETY: Miggy1200 maps SCRDAT at this aligned custom-chip register.
        unsafe { (0x00df_f1f0 as *const u16).read_volatile() }
    }
}

/// Snapshot of Miggy1200 network FPGA transport registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miggy1200NetworkSnapshot {
    /// Unit index (0 Wi-Fi, 1 Ethernet).
    pub unit: u8,
    /// FPGA transport version.
    pub version: u16,
    /// Current hardware reset epoch.
    pub epoch: u16,
    /// Link and online status flags.
    pub status: u16,
    /// TX slots awaiting companion processing.
    pub tx_pending: u16,
    /// TX slots completed by companion.
    pub tx_done: u16,
    /// RX slots ready for CPU.
    pub rx_ready: u16,
    /// Hardware RX drop counter.
    pub rx_drops: u16,
    /// Protocol error counter.
    pub protocol_errors: u16,
    /// Enabled interrupt sources.
    pub irq_mask: u16,
    /// Pending interrupt sources.
    pub irq_pending: u16,
}

/// Read-only access to a present Miggy1200 network transport unit.
pub struct Miggy1200NetworkTransport { base: usize, unit: u8 }

impl Miggy1200NetworkTransport {
    /// Attach only with the Miggy1200 card driver active and a matching FPGA
    /// transport identity. Unit 1 requires the multi-port capability block.
    pub fn attach(exec: &crate::display::Exec, unit: u8) -> Option<Self> {
        if unit > 1 { return None; }
        exec.resident_info(c"Miggy1200.card", false)?;
        const ROOT: usize = 0x00b8_0200;
        // SAFETY: the active Miggy1200 card maps the network register aperture.
        let read = |offset| unsafe { ((ROOT + offset) as *const u16).read_volatile() };
        if unit == 1 {
            if read(0x40) != 0x4e32 || read(0x42) != 1 || read(0x46) != 0x100 || read(0x48) != 2 || read(0x44) & !3 != 0 || read(0x44) & 2 == 0 {
                return None;
            }
        }
        let base = ROOT + usize::from(unit) * 0x100;
        // SAFETY: the card and unit capability checks above bound this read.
        if unsafe { (base as *const u16).read_volatile() } != 0x4e45 ||
            unsafe { ((base + 2) as *const u16).read_volatile() } != 1 { return None; }
        Some(Self { base, unit })
    }

    fn read(&self, offset: usize) -> u16 {
        // SAFETY: attach validated this unit's aperture and identity.
        unsafe { ((self.base + offset) as *const u16).read_volatile() }
    }

    /// Capture transport status and loss counters.
    pub fn snapshot(&self) -> Miggy1200NetworkSnapshot {
        Miggy1200NetworkSnapshot {
            unit: self.unit, version: self.read(2), epoch: self.read(8),
            status: self.read(6), tx_pending: self.read(14), tx_done: self.read(16),
            rx_ready: self.read(30), rx_drops: self.read(48), protocol_errors: self.read(50),
            irq_mask: self.read(10), irq_pending: self.read(12),
        }
    }

    /// Whether FPGA can auto-advance a packet word index per data access.
    pub fn auto_index(&self) -> bool { self.read(0x34) & 0x80 != 0 }

    /// Measure 32 passes of 1024 packet words with explicit or auto indexing.
    /// Returns checksum for reads, or `None` if network queues are active.
    /// Stop TCP/IP stack before calling; this writes slot-zero packet RAM.
    #[inline(never)]
    pub fn pio_bench(&self, buffer: &mut [u16; 1024], read: bool, auto: bool) -> Option<u32> {
        let state = self.snapshot();
        if state.status & 2 != 0 || state.tx_pending != 0 || state.rx_ready != 0 || auto && !self.auto_index() {
            return None;
        }
        // SAFETY: attach checked transport identity; inactive queues above
        // leave slot-zero packet RAM available for this bounded benchmark.
        unsafe {
            ((self.base + 0x14) as *mut u16).write_volatile(0);
            ((self.base + 0x20) as *mut u16).write_volatile(0);
        }
        let (index, data) = if read { (0x22, 0x24) } else { (0x16, 0x18) };
        let mut sink = 0u32;
        for _ in 0..32 {
            if auto {
                // SAFETY: auto-index capability was verified above.
                unsafe { ((self.base + index) as *mut u16).write_volatile(0x8000) };
            }
            for (word, item) in buffer.iter_mut().enumerate() {
                // SAFETY: index is within 1024-word packet slot. Volatile
                // accesses preserve one FPGA bus transaction per word.
                unsafe {
                    if !auto { ((self.base + index) as *mut u16).write_volatile(word as u16); }
                    if read {
                        *item = ((self.base + data) as *const u16).read_volatile();
                        if !auto { sink = sink.wrapping_add(u32::from(*item)); }
                    } else {
                        ((self.base + data) as *mut u16).write_volatile(*item);
                    }
                }
            }
            if read && auto { core::hint::black_box(&*buffer); }
        }
        Some(sink)
    }
}

/// Status flags and diagnostic controls exposed by the active Miggy1200 RTG card.
/// The guard keeps the card open until the last access through this handle.
pub struct Miggy1200RtgStatus {
    _card: crate::Library,
}

/// Failure from a direct Miggy1200 framebuffer fill diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtgFillError {
    /// Card access failed.
    Card,
    /// Another fill is already running.
    Busy,
    /// Hardware did not finish within the bounded poll count.
    Timeout,
    /// Pixel or display descriptor readback did not match.
    Mismatch,
}

/// Failure while writing an RTG1 capture to an open DOS file.
#[cfg(feature = "alloc")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtgDumpError {
    /// Invalid or changing display descriptor.
    Descriptor,
    /// The caller requested cancellation with Ctrl-C.
    Cancelled,
    /// DOS rejected a write.
    File(crate::FileError),
}

#[cfg(feature = "alloc")]
impl core::fmt::Display for RtgDumpError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor => f.write_str("invalid or changing RTG framebuffer"),
            Self::Cancelled => f.write_str("RTG capture cancelled"),
            Self::File(error) => core::fmt::Display::fmt(error, f),
        }
    }
}

#[cfg(feature = "alloc")]
impl core::error::Error for RtgDumpError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self { Self::File(error) => Some(error), _ => None }
    }
}

#[cfg(feature = "alloc")]
impl From<crate::FileError> for RtgDumpError {
    fn from(error: crate::FileError) -> Self { Self::File(error) }
}

impl Miggy1200RtgStatus {
    /// Open the active card and check its register ID before granting access.
    pub fn attach(exec: &crate::display::Exec) -> Option<Self> {
        let resident = exec.resident_info(c"Miggy1200.card", false)?;
        let card = crate::Library::open(c"Miggy1200.card", 2)?;
        // Miggy1200.card's Open returns its resident base. Reject a replacement
        // between the list lookup and open before reading hardware.
        if card.raw() as usize != resident.address as usize { return None; }
        // SAFETY: the open card maps this aligned register and remains held by Self.
        let id = unsafe { (0x00b8_010e as *const u16).read_volatile() };
        (id == 0x8322).then_some(Self { _card: card })
    }

    /// Write the RTG1 header and framebuffer to an open file without allocating
    /// a framebuffer-sized buffer. Pixels may change while the display is live.
    /// The caller owns the output file and checks its final close result.
    #[cfg(feature = "alloc")]
    pub fn write_framebuffer_dump(
        &self,
        exec: &crate::display::Exec,
        file: &crate::File<'_>,
    ) -> Result<u32, RtgDumpError> {
        // SAFETY: the open card maps these nine aligned display registers.
        let registers = || core::array::from_fn(|i| unsafe {
            ((0x00b8_0100 + 2 * i) as *const u16).read_volatile()
        });
        let initial: [u16; 9] = registers();
        let layout = crate::rtg_dump::layout(initial).ok_or(RtgDumpError::Descriptor)?;
        let check = || {
            if exec.take_ctrl_c() { return Err(RtgDumpError::Cancelled); }
            // Word eight is the live missed-line counter and status flags.
            if registers()[..8] != initial[..8] { return Err(RtgDumpError::Descriptor); }
            Ok(())
        };
        file.write_all(&layout.header).map_err(RtgDumpError::File)?;
        check()?;
        // SAFETY: layout checked the full range against the card's VRAM aperture.
        // The card remains open while DOS consumes the bytes synchronously.
        unsafe { file.write_all_from_raw(layout.start as *const u8, layout.length as usize) }
            .map_err(RtgDumpError::File)?;
        check()?;
        Ok(layout.length)
    }

    /// Return low four status bits: mode valid, first line ready, overrun, displayed.
    pub fn read(&self) -> u8 {
        (self.word() & 0x0f) as u8
    }

    /// Return missed line requests since the last RTG clear, capped at 255.
    pub fn missed_lines(&self) -> u8 {
        (self.word() >> 8) as u8
    }

    /// Current HDMI front-porch counter, if FPGA reports a supported value.
    pub fn hdmi_front_porch(&self) -> Option<u16> {
        // SAFETY: `attach` checked the active card and nearby RTG identity.
        let value = unsafe { (0x00b8_0112 as *const u16).read_volatile() };
        (12..=24).contains(&value).then_some(value)
    }

    /// Change HDMI front porch within the FPGA's 12..24 counter range.
    /// Returns false without a write if current or requested value is invalid.
    pub fn set_hdmi_front_porch(&self, porch: u16) -> bool {
        if !(12..=24).contains(&porch) || self.hdmi_front_porch().is_none() { return false; }
        // SAFETY: `attach` checked the active card, and both values are within
        // the FPGA register contract. Readback confirms the frame setting.
        unsafe { (0x00b8_0112 as *mut u16).write_volatile(porch) };
        self.hdmi_front_porch() == Some(porch)
    }

    /// Clear the sticky missed-line diagnostic for the next measurement.
    pub fn clear_missed_lines(&self) {
        // SAFETY: `attach` checked the active card and its adjacent register ID.
        unsafe { (0x00b8_0110 as *mut u16).write_volatile(1) };
    }

    /// Show eight RGB565 bars in PAL 720, 768, or 832 by 576 test mode.
    /// Changes display output until the card or another program resets it.
    pub fn show_pal_rgb565_bars(&self, width: u16) -> bool {
        if width != 720 && width != 768 && width != 832 { return false; }
        self.show_rgb565_bars(width, 576)
    }

    /// Show the standard 720x480 RGB565 bars from RTGTest.
    /// Changes display output until the card or another program resets it.
    pub fn show_standard_rgb565_bars(&self) -> bool {
        self.show_rgb565_bars(720, 480)
    }

    fn show_rgb565_bars(&self, width: u16, height: u16) -> bool {
        // SAFETY: attach checked the active card and ID, and all layouts fit
        // inside its mapped VRAM. This handle keeps the aperture resident.
        unsafe {
            let mut frame = 0x0200_0000 as *mut u16;
            for _ in 0..height {
                crate::rtg_bars::rgb565_row(width as usize, |pixel| {
                    frame.write_volatile(pixel);
                    frame = frame.add(1);
                });
            }
        }
        self.activate_test_mode::<4>(width, height, width * 2)
    }

    /// Set one of the card's 256 hardware palette entries (packed 0xRRGGBB).
    /// Indexed displays reflect the change immediately. OS palette tables stay intact.
    pub fn set_palette_entry(&self, index: u8, rgb: u32) {
        let address = (0x00b8_0400 as *mut u32).wrapping_add(usize::from(index));
        // SAFETY: attach verified the card. Each u8 index selects one aligned register.
        unsafe { address.write_volatile(rgb & 0x00ff_ffff) };
    }

    /// Show eight 90-pixel indexed bars in the board's diagnostic framebuffer.
    /// Replaces its pixels and palette and leaves direct scanout active until RTGOff.
    pub fn show_indexed_bars(&self, first_color: u32) -> bool {
        self.draw_indexed_bars([first_color, 0x00ff00, 0x0000ff, 0xffffff,
                                0, 0xffff00, 0x00ffff, 0xff00ff])
    }

    /// Display the original mode-valid, first-line and display flags in the first bar.
    pub fn inspect_indexed_status(&self) -> Option<u8> {
        let status = self.read();
        self.show_indexed_bars(crate::rtg_bars::status_color(status)).then_some(status)
    }

    /// Display bits 0 through 7 of the original pixel format as green or red bars.
    pub fn inspect_indexed_format(&self) -> bool {
        // SAFETY: attach checked the card and keeps its register aperture mapped.
        let format = unsafe { (0x00b8_0104 as *const u16).read_volatile() };
        self.draw_indexed_bars(crate::rtg_bars::format_palette(format))
    }

    /// Display the eight original descriptor checks from RTGInspectRegs8.
    pub fn inspect_indexed_registers(&self) -> bool {
        let mut registers = [0; 8];
        for (i, value) in registers[..7].iter_mut().enumerate() {
            // SAFETY: these seven aligned words are the checked board's display descriptor.
            *value = unsafe { (0x00b8_0100 as *const u16).add(i).read_volatile() };
        }
        registers[7] = self.word();
        self.draw_indexed_bars(crate::rtg_bars::register_palette(registers))
    }

    fn draw_indexed_bars(&self, colors: [u32; 8]) -> bool {
        for (index, color) in colors.into_iter().enumerate() {
            self.set_palette_entry(index as u8, color);
        }
        let mut frame = 0x0200_0000 as *mut u16;
        for _ in 0..480 {
            crate::rtg_bars::indexed_row(|pair| {
                // SAFETY: each of 480 rows has exactly 360 words in the mapped 2 MiB VRAM.
                unsafe {
                    frame.write_volatile(pair);
                    frame = frame.add(1);
                }
            });
        }
        self.activate_test_mode::<35>(720, 480, 720)
    }

    /// Show alternating red and green indexed pixels for the byte-order diagnostic.
    pub fn show_indexed_pixel_order(&self) -> bool {
        self.set_palette_entry(1, 0xff0000);
        self.set_palette_entry(2, 0x00ff00);
        let mut frame = 0x0200_0000 as *mut u16;
        for _ in 0..480 {
            crate::rtg_bars::pixel_order_row(|pair| {
                // SAFETY: 360 aligned words per row fit in the checked board's VRAM.
                unsafe {
                    frame.write_volatile(pair);
                    frame = frame.add(1);
                }
            });
        }
        self.activate_test_mode::<35>(720, 480, 720)
    }

    fn activate_test_mode<const FORMAT: u16>(&self, width: u16, height: u16, stride: u16) -> bool {
        // SAFETY: the card is held open. No waits occur while publishing the descriptor.
        unsafe {
            exec::Forbid(exec_base());
            (0x00b8_0100 as *mut u32).write_volatile(0x0200_0000);
            (0x00b8_0104 as *mut u16).write_volatile(FORMAT);
            (0x00b8_0108 as *mut u16).write_volatile(width);
            (0x00b8_010a as *mut u16).write_volatile(height);
            (0x00b8_010c as *mut u16).write_volatile(stride);
            // P96 can leave pixels blanked on the native desktop. Enable alone keeps them black.
            let display_control = (0x00b8_011c as *const u16).read_volatile() & 0x8000 != 0;
            let blank = 0x00b8_011a as *mut u16;
            if display_control {
                blank.write_volatile(0);
            }
            (0x00b8_0106 as *mut u16).write_volatile(1);
            let active = self.test_mode_matches::<FORMAT>(width, height, stride) && (!display_control || blank.read_volatile() == 0);
            exec::Permit(exec_base());
            active
        }
    }

    /// Fill and verify eight RGB565 bars through the FPGA blitter.
    /// An already busy engine is left alone. Failed fills do not enable test output.
    pub fn test_rgb565_fill(&self) -> Result<(), RtgFillError> {
        self.test_fill(false)
    }

    /// Fill and verify eight indexed bars through the FPGA blitter.
    /// An already busy engine is left alone. Failed fills do not enable test output.
    pub fn test_indexed_fill(&self) -> Result<(), RtgFillError> {
        self.test_fill(true)
    }

    fn test_fill(&self, indexed: bool) -> Result<(), RtgFillError> {
        let spec = crate::rtg_fill::FillSpec::new(indexed);
        // SAFETY: attach checked the card ID. Every fill and readback address
        // is within the 2 MiB VRAM aperture, as checked by the layout oracle.
        let exec = amiga_sys::Exec::open(0).map_err(|_| RtgFillError::Card)?;
        unsafe {
            let blit = 0x00b8_0120 as *mut u16;
            let frame = 0x0200_0000 as *mut u16;
            for (index, color) in spec.colors.into_iter().enumerate() {
                let start = frame.add(index * spec.bar_words());
                let probes = [start, start.add(spec.last_first_row()), start.add(spec.last_bar())];
                {
                    // Another task must not change a partially written DMA descriptor.
                    let _guard = exec.Forbid();
                    if blit.add(6).read_volatile() & 1 != 0 {
                        return Err(RtgFillError::Busy);
                    }
                    if index == 0 { self.restore_native_output(); }
                    for probe in probes { probe.write_volatile(0xdead); }
                    blit.cast::<u32>().write_volatile(start as u32);
                    blit.add(2).write_volatile(spec.words_per_row as u16);
                    blit.add(3).write_volatile(60);
                    blit.add(4).write_volatile(spec.words_per_row as u16);
                    blit.add(5).write_volatile(color);
                    blit.add(6).write_volatile(1);
                }
                let mut complete = false;
                for _ in 0..1_000_000 {
                    if blit.add(6).read_volatile() & 1 == 0 {
                        complete = true;
                        break;
                    }
                }
                if !complete { return Err(RtgFillError::Timeout); }
                if probes.into_iter().any(|probe| probe.read_volatile() != color) {
                    return Err(RtgFillError::Mismatch);
                }
            }
        }
        let _guard = exec.Forbid();
        let active = if indexed {
            let colors = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00,
                          0x00ffff, 0xff00ff, 0xffffff, 0x808080];
            for (index, rgb) in colors.into_iter().enumerate() {
                self.set_palette_entry(1 + index as u8, rgb);
            }
            self.activate_test_mode::<35>(720, 480, 720)
        } else {
            self.activate_test_mode::<4>(720, 480, 1440)
        };
        if active { Ok(()) } else {
            self.restore_native_output();
            Err(RtgFillError::Mismatch)
        }
    }

    /// Check RTGTest8 status across 45 frames and color its health bar.
    /// Returns `None` unless the indexed test mode is active. Register status
    /// alone cannot prove that the HDMI picture is visible.
    pub fn test_indexed_scanout(&self, graphics: &crate::display::Graphics<'_>) -> Option<bool> {
        // Check and clear in one task scheduling interval, just as for the palette write.
        // SAFETY: Exec is present in this task. Both register accesses are nonblocking.
        unsafe { exec::Forbid(exec_base()) };
        let active = self.indexed_test_mode();
        if active { self.clear_missed_lines(); }
        // SAFETY: balances Forbid above, including when the mode was rejected.
        unsafe { exec::Permit(exec_base()) };
        if !active { return None; }
        // The original loop measures about 0.9 seconds on the PAL test machine.
        for _ in 0..45 { graphics.wait_frame(); }
        // Keep another task from switching modes between check and palette write.
        // SAFETY: Exec is present for a running AmigaOS task.
        unsafe { exec::Forbid(exec_base()) };
        let mode = self.indexed_test_mode();
        let healthy = self.word() == 0x000b;
        if mode {
            self.set_palette_entry(4, if healthy { 0x0000_ff00 } else { 0x00ff_0000 });
        }
        // SAFETY: balances Forbid above.
        unsafe { exec::Permit(exec_base()) };
        mode.then_some(healthy)
    }

    fn indexed_test_mode(&self) -> bool {
        self.test_mode_matches::<35>(720, 480, 720)
    }

    fn test_mode_matches<const FORMAT: u16>(&self, width: u16, height: u16, stride: u16) -> bool {
        // SAFETY: `attach` verified the active card and its register ID.
        unsafe {
            (0x00b8_0100 as *const u32).read_volatile() == 0x0200_0000
                && (0x00b8_0104 as *const u16).read_volatile() == FORMAT
                && (0x00b8_0106 as *const u16).read_volatile() == 1
                && (0x00b8_0108 as *const u16).read_volatile() == width
                && (0x00b8_010a as *const u16).read_volatile() == height
                && (0x00b8_010c as *const u16).read_volatile() == stride
        }
    }

    /// Disable test RTG output and restore the native display path.
    pub fn restore_native_output(&self) {
        // SAFETY: `attach` checked the active card and its adjacent register ID.
        unsafe { (0x00b8_0106 as *mut u16).write_volatile(0) };
    }

    /// Verify both byte lanes of the first 64 VRAM words, restoring each word.
    /// The active display can flicker while these temporary writes run.
    pub fn test_vram_byte_lanes(&self) -> bool {
        // SAFETY: `attach` checked the active card and its register ID. The
        // card maps the byte-addressable VRAM aperture at $02000000. Forbid
        // keeps another task from drawing between each word's save and restore.
        unsafe {
            let exec = exec_base();
            exec::Forbid(exec);
            let base = 0x0200_0000 as *mut u8;
            let mut passed = true;
            for index in 0..64 {
                let bytes = base.add(index * 2);
                let word = bytes.cast::<u16>();
                let saved = word.read_volatile();
                bytes.write_volatile(0x5a);
                bytes.add(1).write_volatile(0xa5);
                passed = word.read_volatile() == 0x5aa5;
                if passed {
                    bytes.write_volatile(0xc3);
                    bytes.add(1).write_volatile(0x3c);
                    passed = word.read_volatile() == 0xc33c;
                }
                word.write_volatile(saved);
                if !passed { break; }
            }
            exec::Permit(exec);
            passed
        }
    }

    fn word(&self) -> u16 {
        // SAFETY: `attach` checked the active card and its adjacent register ID.
        unsafe { (0x00b8_0110 as *const u16).read_volatile() }
    }
}

/// Highest 68k CPU class reported by Exec's attention flags.
///
/// Exec may underreport a CPU. Apollo 68080 has
/// no distinct standard NDK flag and may report as 68060. This value alone
/// must not authorize CPU-specific instructions: 68060 lacks some 68040 opcodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CpuClass {
    /// 68000 or compatible.
    M68000,
    /// 68010 or compatible.
    M68010,
    /// 68020 or compatible.
    M68020,
    /// 68030 or compatible.
    M68030,
    /// 68040 or compatible.
    M68040,
    /// 68060 or compatible; this does not identify Apollo 68080.
    M68060,
}

/// Floating-point unit class reported by Exec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpuClass {
    /// No hardware FPU reported.
    None,
    /// Motorola 68881.
    M68881,
    /// Motorola 68882.
    M68882,
    /// Integrated 68040/68060-compatible FPU.
    Integrated,
}

/// Native Amiga custom-chip generation reported by graphics.library.
///
/// RTG modes are separate from the native chipset and may coexist with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chipset {
    /// Original Chip Set.
    Ocs,
    /// Enhanced Chip Set.
    Ecs,
    /// Advanced Graphics Architecture.
    Aga,
    /// Mixed or unrecognized chip-revision flags.
    Unknown,
}

pub(crate) fn cpu_class(flags: u32) -> CpuClass {
    if flags & t::AFF_68060 != 0 {
        CpuClass::M68060
    } else if flags & t::AFF_68040 != 0 {
        CpuClass::M68040
    } else if flags & t::AFF_68030 != 0 {
        CpuClass::M68030
    } else if flags & t::AFF_68020 != 0 {
        CpuClass::M68020
    } else if flags & t::AFF_68010 != 0 {
        CpuClass::M68010
    } else {
        CpuClass::M68000
    }
}

pub(crate) fn fpu_class(flags: u32) -> FpuClass {
    if flags & t::AFF_FPU40 != 0 {
        FpuClass::Integrated
    } else if flags & t::AFF_68882 != 0 {
        FpuClass::M68882
    } else if flags & t::AFF_68881 != 0 {
        FpuClass::M68881
    } else {
        FpuClass::None
    }
}

pub(crate) fn chipset(bits: u32) -> Chipset {
    let ecs = t::GFXF_HR_AGNUS | t::GFXF_HR_DENISE;
    let aga = t::GFXF_AA_ALICE | t::GFXF_AA_LISA;
    if bits & aga == aga {
        Chipset::Aga
    } else if bits & aga != 0 {
        Chipset::Unknown
    } else if bits & ecs == ecs {
        Chipset::Ecs
    } else if bits & ecs == 0 {
        Chipset::Ocs
    } else {
        Chipset::Unknown
    }
}

pub(crate) fn native_monitor(id: u32) -> bool {
    matches!(
        id & t::MONITOR_ID_MASK,
        t::DEFAULT_MONITOR_ID
            | t::NTSC_MONITOR_ID
            | t::PAL_MONITOR_ID
            | t::VGA_MONITOR_ID
            | t::A2024_MONITOR_ID
            | t::PROTO_MONITOR_ID
            | t::EURO72_MONITOR_ID
            | t::EURO36_MONITOR_ID
            | t::SUPER72_MONITOR_ID
            | t::DBLNTSC_MONITOR_ID
            | t::DBLPAL_MONITOR_ID
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_classes() {
        assert_eq!(cpu_class(t::AFF_68020 | t::AFF_68040), CpuClass::M68040);
        assert_eq!(cpu_class(t::AFF_68060 | t::AFF_FPGA), CpuClass::M68060);
        assert_eq!(fpu_class(t::AFF_68040), FpuClass::None);
        assert_eq!(fpu_class(t::AFF_68882), FpuClass::M68882);
        assert_eq!(fpu_class(t::AFF_FPU40), FpuClass::Integrated);
        assert_eq!(chipset(0), Chipset::Ocs);
        assert_eq!(chipset(t::SETCHIPREV_ECS), Chipset::Ecs);
        assert_eq!(chipset(t::SETCHIPREV_AA), Chipset::Aga);
        assert_eq!(chipset(t::SETCHIPREV_ECS | t::GFXF_AA_MLISA), Chipset::Ecs);
        assert_eq!(chipset(t::GFXF_AA_ALICE), Chipset::Unknown);
        assert_eq!(chipset(t::GFXF_HR_AGNUS), Chipset::Unknown);
        assert!(native_monitor(t::PAL_MONITOR_ID));
        assert!(!native_monitor(0x5004_1000));
    }
}

/// Failure while using the optional Miggy1200 CPU and memory counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileError {
    /// Active Miggy1200 card could not be held open.
    Card,
    /// FPGA does not advertise the supported 64-word counter contract.
    Unavailable,
    /// Another measurement is active or the counter block is resetting.
    Busy,
    /// Exec could not allocate tracking state.
    NoMemory,
    /// Marker completion did not arrive within the bounded poll count.
    Timeout,
    /// Counter block reported an error or omitted the expected marker bit.
    Status,
    /// Sequence or epoch changed during the snapshot.
    Incoherent,
}

/// One stable 64-word counter snapshot, including the C wire-format CRC.
pub struct ProfileSnapshot {
    /// Counter contract version, `0x0101` or `0x0102`.
    pub version: u16,
    /// Counter epoch sampled across the complete read.
    pub epoch: u32,
    /// Counter sequence sampled across the complete read.
    pub sequence: u32,
    /// CRC32 over each word's big-endian bytes.
    pub crc32: u32,
    /// All 64 counter words.
    pub words: [u32; crate::profile_counters::WORDS],
}

/// Owned access to the optional FPGA CPU and memory counters.
pub struct Miggy1200ProfileCounters {
    // Tracked child must drop before the card, including at program exit.
    session: amiga_sys::exit::Tracked<CounterSession>,
    _card: Miggy1200RtgStatus,
}

struct CounterSession {
    version: u16,
    // Expected (sequence, epoch) after our BEGIN is acknowledged.
    active: Option<(u32, u32)>,
}

impl CounterSession {
    fn read(&self, index: usize) -> u16 {
        // SAFETY: the parent card maps these aligned 16-bit profiler registers.
        unsafe { ((0x00b8_0300 + index * 2) as *const u16).read_volatile() }
    }

    fn write(&self, index: usize, value: u16) {
        // SAFETY: only the marker and snapshot index registers are written.
        unsafe { ((0x00b8_0300 + index * 2) as *mut u16).write_volatile(value) };
    }

    fn pair(&self, high: usize) -> u32 {
        (u32::from(self.read(high)) << 16) | u32::from(self.read(high + 1))
    }

    fn stamp(&self) -> (u32, u32) { (self.pair(8), self.pair(10)) }

    fn ready(&self) -> Result<u16, ProfileError> {
        for _ in 0..100_000 {
            let status = self.read(3);
            if status & crate::profile_counters::BUSY == 0 { return Ok(status); }
        }
        Err(ProfileError::Timeout)
    }

    fn stop(&mut self) -> Result<(u32, u32), ProfileError> {
        let expected = self.active.ok_or(ProfileError::Status)?;
        let status = self.ready()?;
        if !crate::profile_counters::marker_ready(1, status)
            || status & crate::profile_counters::VALID != 0 || self.stamp() != expected
        {
            self.active = None;
            return Err(ProfileError::Incoherent);
        }
        self.write(4, 2);
        self.active = None;
        let status = self.ready()?;
        let stopped = (expected.0.wrapping_add(1), expected.1);
        if !crate::profile_counters::coherent(stopped, self.stamp(), status) {
            return Err(ProfileError::Incoherent);
        }
        Ok(stopped)
    }
}

impl Drop for CounterSession {
    fn drop(&mut self) {
        if self.active.is_some() {
            if let Ok(exec) = amiga_sys::Exec::open(0) {
                let _guard = exec.Forbid();
                let _ = self.stop();
            }
        }
    }
}

impl Miggy1200ProfileCounters {
    /// Check the active card, profiler ID, supported schema and register count.
    pub fn attach(exec: &crate::display::Exec) -> Result<Self, ProfileError> {
        let card = Miggy1200RtgStatus::attach(exec).ok_or(ProfileError::Card)?;
        let mut session = CounterSession { version: 0, active: None };
        session.version = crate::profile_counters::version(session.read(0), session.read(1), session.read(2))
            .ok_or(ProfileError::Unavailable)?;
        // SAFETY: the card lives in the same owner and drops after its child.
        let session = unsafe { amiga_sys::exit::Tracked::with_parent(session, card._card.parent()) }
            .map_err(|_| ProfileError::NoMemory)?;
        Ok(Self { session, _card: card })
    }

    /// Clear a previous result or idle error before an externally triggered
    /// measurement. Return the hardware schema for the observer handshake.
    /// An active measurement, including one owned by another task, is preserved.
    pub fn prepare(&mut self) -> Result<u16, ProfileError> {
        let exec = amiga_sys::Exec::open(0).map_err(|_| ProfileError::Status)?;
        let _guard = exec.Forbid();
        let session = &mut *self.session;
        if session.active.is_some() || !crate::profile_counters::can_clear(session.read(3)) {
            return Err(ProfileError::Busy);
        }
        session.write(4, 0);
        let status = session.ready()?;
        if status & (crate::profile_counters::VALID | crate::profile_counters::ERROR |
                     crate::profile_counters::BEGUN | crate::profile_counters::RESET) != 0 {
            return Err(ProfileError::Status);
        }
        Ok(session.version)
    }

    /// Begin a measurement only if the FPGA has no active window.
    pub fn begin(&mut self) -> Result<(), ProfileError> {
        self.begin_with(|| ())
    }

    /// Sample the low E-clock word immediately before START. The caller can
    /// use wrapping subtraction with the sample returned by `finish_timed`.
    pub fn begin_timed(&mut self, timer: &amiga_sys::timer::Device<'_>) -> Result<u32, ProfileError> {
        self.begin_with(|| Self::clock_low(timer))
    }

    fn clock_low(timer: &amiga_sys::timer::Device<'_>) -> u32 {
        let mut clock = amiga_sys::types::EClockVal { ev_hi: 0, ev_lo: 0 };
        timer.ReadEClock(&mut clock);
        clock.ev_lo
    }

    fn begin_with<T>(&mut self, sample: impl FnOnce() -> T) -> Result<T, ProfileError> {
        let exec = amiga_sys::Exec::open(0).map_err(|_| ProfileError::Status)?;
        let _guard = exec.Forbid();
        let s = &mut *self.session;
        if s.active.is_some() || !crate::profile_counters::can_begin(s.read(3)) {
            return Err(ProfileError::Busy);
        }
        let (sequence, epoch) = s.stamp();
        let expected = (sequence.wrapping_add(1), epoch);
        s.active = Some(expected);
        let time = sample();
        s.write(4, 1);
        let status = s.ready()?;
        if !crate::profile_counters::marker_ready(1, status)
            || status & crate::profile_counters::VALID != 0 || s.stamp() != expected
        {
            return Err(ProfileError::Incoherent);
        }
        Ok(time)
    }

    /// Stop our window and copy its stable counters before another task can select an index.
    pub fn finish(&mut self) -> Result<ProfileSnapshot, ProfileError> {
        self.finish_with(|| ()).map(|(_, record)| record)
    }

    /// Sample the low E-clock word and stop the counters on the same task slice.
    /// Snapshot formatting and CRC calculation stay outside the timed window.
    pub fn finish_timed(&mut self, timer: &amiga_sys::timer::Device<'_>)
        -> Result<(u32, ProfileSnapshot), ProfileError>
    {
        self.finish_with(|| Self::clock_low(timer))
    }

    fn finish_with<T>(&mut self, sample: impl FnOnce() -> T) -> Result<(T, ProfileSnapshot), ProfileError> {
        let exec = amiga_sys::Exec::open(0).map_err(|_| ProfileError::Status)?;
        let s = &mut *self.session;
        let mut words = [0; crate::profile_counters::WORDS];
        let (time, (sequence, epoch)) = {
            let _guard = exec.Forbid();
            let time = sample();
            let stamp = s.stop()?;
            for (index, word) in words.iter_mut().enumerate() {
                s.write(5, index as u16);
                *word = s.pair(6);
            }
            if !crate::profile_counters::coherent(stamp, s.stamp(), s.read(3)) {
                return Err(ProfileError::Incoherent);
            }
            (time, stamp)
        };
        Ok((time, ProfileSnapshot { version: s.version, epoch, sequence,
            crc32: crate::profile_counters::crc32(&words), words }))
    }
}
