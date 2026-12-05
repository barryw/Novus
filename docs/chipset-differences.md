# OCS, ECS, and AGA differences and abstraction points

**Status:** design inventory, not implemented or full native qualification.
This covers Amiga native custom chips. CPU/FPU differences live in
[processor differences](cpu-differences.md); RTG modes have separate hardware
and must not inherit native Copper or sprite promises merely because an AGA
chipset is also present.

## First rule: inspect capabilities and selected mode

`Chipset::{Ocs,Ecs,Aga,Unknown}` is a useful summary, but not enough to
authorize a feature. ECS Agnus and Denise can be present independently; larger
rasters depend on Agnus, while SuperHires and Productivity modes need both.
AmigaOS exposes chip revision bits per component and a display database with
mode properties and availability. L2 should derive a compact capability
snapshot from those sources when opening a native screen, then validate its
actual ModeID. Retain the individual source flags so mixed hardware stays
representable. [Chip version detection](https://wiki.amigaos.net/wiki/Classic_Graphics_Primitives#Determining_Chip_Versions),
[display database](https://wiki.amigaos.net/wiki/Display_Database).

Use OCS-compatible effects as the portable native baseline; treat ECS and AGA
as additional capabilities selected when a screen is opened. Unlike CPU ISA,
these display choices need no separate executable: one 68020-baseline binary
can contain all three program encodings and select one at setup. An explicitly
AGA-only application may instead declare that requirement for diagnostics and
packaging. Never silently downgrade a requested effect.

Current L3 has a coarse `Chipset` query and reports partial/mixed revision
flags as `Unknown`; it does not expose the per-feature capabilities proposed
here. See [`amiga/src/hardware.rs`](../toolchain/crates/amiga/src/hardware.rs).

## Capability matrix

| Area | OCS baseline | ECS addition | AGA addition | Owner / abstraction point |
| --- | --- | --- | --- | --- |
| Palette | 32 color registers, 4 bits per RGB channel. | Still 32 registers; SuperHires has special color interpretation. | 256 palette entries from 24-bit RGB; banked access through 32 color register addresses. | L3 `Rgb4`/`Rgb8` and palette index; L2 compiles native register writes and validates mode. |
| Bitplanes and modes | Planar low/high resolution, HAM6 and Extra Half-Brite where mode supports them. | SuperHires and programmable scan modes when matching Agnus and Denise are present; raster limits increase with enhanced Agnus. | Up to eight bitplanes, 256-color modes, HAM8, wider fetch modes; actual combination depends on bandwidth and display mode. | Screen/bitmap descriptors plus OS display database; no forced software conversion. |
| Copper | Ordered WAIT/MOVE/SKIP and custom-register writes. | More display-control registers and timing combinations. | Palette bank/low-half selection, bitplane/sprite fetch modes, sprite color-bank controls. | One ordered `CopperProgram`; typed register values and chipset-aware install compiler. L1 keeps raw words. |
| Sprites | Eight DMA channels, 16-pixel native sprite data, attached pairs. | Display and border behavior varies with enhanced video modes. | Wider and higher-resolution sprites, bank selection, distinct fetch/data formats. | One `Sprite` API with explicit width, format, channel and mode; L2 validates/retains Chip RAM. |
| Blitter | Native planar minterms and bounded rectangle size. | Larger operation size with enhanced Agnus. | Reuse native blitter model; higher display bandwidth does not itself imply faster blits. | Same blit operation; L2 validates size and DMA lifetime. Explicit tiling helper if needed. |
| Chip RAM and bus | Custom-chip DMA needs Chip RAM. | Addressable raster/Chip RAM limits can grow with Agnus revision. | Wider bitplane and sprite fetch options increase bandwidth demands. | `ChipBitMap` allocation and mode validation; query available memory, never infer capacity from chipset name. |
| Audio and other chips | Paula/audio-device path. | No separate audio backend identified by this graphics-chipset inventory. | Same rule pending hardware qualification. | Keep shared audio API; do not invent OCS/ECS/AGA audio backend without a real capability difference. |

AmigaOS describes 32 color registers on OCS/ECS and different OCS/ECS blitter
size limits: 992×1,024 versus 32,736×32,768.
[Graphics primitives](https://wiki.amigaos.net/wiki/Graphics_Primitives).
Its Workbench monitor guide documents ECS SuperHires and AGA's 256-color
palette, plus larger/higher-resolution sprites.
[Monitor modes](https://wiki.amigaos.net/wiki/AmigaOS_Manual:_Workbench_Monitors).
The original [Amiga Hardware Reference Manual](https://www.ikod.se/wp-content/uploads/2020/08/Amiga_Hardware_Reference_Manual_3rd_Edition.pdf)
covers OCS/ECS register behavior; a contemporary [AGA register guide](https://github.com/rkrajnc/minimig-mist/blob/master/doc/amiga/aga/AGA.guide)
documents banked palette writes, `FMODE`, `BPLCON4`, eight bitplanes, and
wider sprite fetches. Qualify those low-level sequences against actual AGA
hardware before treating that guide as implementation proof.

## API boundaries

1. **L1:** expose NDK, hardware register addresses, and exact Copper words.
   Unchecked register programming remains explicitly unsafe. Do not remap
   `COLOR00` to an invented 256-register address space: AGA banks the original
   register addresses.
2. **L2:** resolve chip component flags, available ModeID, palette precision,
   bitplane/fetch constraints, sprite format, blitter dimensions, and Chip RAM
   at resource creation or Copper installation. Compile AGA bank and high/low
   color writes into the right ordered instructions. Preserve and restore
   relevant register state around generated sequences; reject combinations
   whose effects cannot be proven safe. Keep OS-owned ViewPort/Copper lifecycle
   and DMA ownership here.
3. **L3:** expose screen, bitmap, Copper, sprite, and blitter concepts that match
   Amiga hardware. Common operations work on every compatible native mode;
   advanced requests return `UnsupportedFeature` or an equivalent error when
   unavailable. Never silently reduce RGB precision, replace a hardware
   sprite with CPU drawing, change display mode, or split a large blit without
   an explicit cost-bearing operation.
4. **Compiler:** if chipset/mode and values are statically known, catch invalid
   bitplane counts, palette indices, sprite widths, register access, and
   impossible mode combinations. Warn on suspicious raw L1/L2 register use.
   Without a declared chipset, preserve portability and let L2 validate the
   actual machine at setup. No validation per scanline or frame.

For example, `program.at_line(80).color(0, Rgb4::RED)` can use the common
COLOR00 path. An AGA `Rgb8` palette change needs bank selection and multiple
ordered writes; it is a distinct operation with instruction count known when
the program is compiled. Safe raw Copper sequences that write `BPLCON3` or
`FMODE` must be validated against the whole program's register state. Exact,
unchecked words stay at the L1/L2 unsafe boundary. The
[Copper API design](copper-api-design.md) owns the fuller call map.

## Qualification and gaps

Start with OCS-compatible color bars, ECS SuperHires/mixed-chip mode rejection,
and AGA 24-bit palette, eight-plane screen, and wide-sprite examples. Check
Copper instruction count/order, blitter limit handling, display restore, and
Chip RAM use in FS-UAE, then on matching hardware. Current
[runtime evidence](../hardware-evidence/2026-12-03/README.md) covers ECS
profiles in FS-UAE and AGA detection on Miggy1200; it does not qualify these
graphics operations. Real OCS/ECS and all AGA effect paths remain open.
