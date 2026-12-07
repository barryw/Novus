# Chip memory requirements

Which AmigaOS arguments must point to chip RAM. Input for SDK design: a safe
API takes `Chip`-allocated data (`std::os::amigaos::memory::Chip`) wherever
this table says "required", so passing other memory is a compile error.

Status: first pass. Rows under "Not documented" need a hardware test before
an API is typed either way.

## Sources

- NDK 3.2R4 autodocs (`Autodocs/*.doc`), cited as file and line.
- *ROM Kernel Reference Manual: Libraries*, 3rd edition ("Libraries").
- *ROM Kernel Reference Manual: Devices*, 3rd edition ("Devices").
- *Amiga Hardware Reference Manual*, 3rd edition ("Hardware").

Manual page numbers are PDF page indexes of the scanned books, not printed
page numbers. The scans were read through their OCR text layer.

The general rule, Hardware p184 and p278: the blitter and every DMA channel
can address chip memory only. "Disk data, sprite data, bitplane data, audio
data, copper lists and anything that will be blitted or accessed by custom
chip DMA must be located in chip memory." An OS call needs chip memory when
it hands the caller's pointer to that hardware without copying.

## Required

| API | Argument or field | Source | OS versions |
|---|---|---|---|
| `intuition` `Image` (`DrawImage`, gadget, menu, and requester imagery) | `ImageData` | Libraries p234, p235 | all |
| `intuition` `BoolInfo` (masked boolean gadgets) | `Mask` | Libraries p147 | all |
| `intuition` `SetPointer` | sprite image data | Libraries p215, p282 | all |
| `graphics` `ChangeSprite` | `newdata` image | Libraries p627; `graphics.doc:2174` | all |
| `graphics` `VSprite` (`AddVSprite`) | `ImageData`, `CollMask` | Libraries p633, p655 | all |
| `graphics` `VSprite` | `BorderLine` | Libraries p672 (example code only) | all |
| `graphics` `Bob` (`AddBob`) | `ImageData` (through its `VSprite`), `SaveBuffer`, `ImageShadow` | Libraries p643, p645, p646 | all |
| `graphics` `DBufPacket` | `BufBuffer` | Libraries p653 | all |
| `graphics` `BltBitMap`, `BltBitMapRastPort` | `tempA`, when given | Libraries p605; `graphics.doc:1397` | all |
| `graphics` `BltMaskBitMapRastPort` | `bltmask` | Libraries p606; `graphics.doc:1819` | all |
| `graphics` `BltClear` | `memblock` | Libraries p600 | all |
| `graphics` `InitTmpRas` (area fill, `Flood`, `ScrollRaster` on a SuperBitMap) | `buffer` | `graphics.doc:4007` | all |
| `graphics` `BitMap` built by hand (`InitBitMap`) for display or blitting | `Planes[]` | Libraries p22, p926; Hardware p184 | all |
| `audio.device` `CMD_WRITE` | `ioa_Data` | `audio.doc:734`; Libraries p923; Hardware p153 | all |
| `trackdisk.device` `TD_RAWREAD`, `TD_RAWWRITE` | `io_Data` | `trackdisk.doc:566`, `:635` | all |
| `workbench` `AddAppIconA` and other `DiskObject` imagery | `Image.ImageData` | `wb.doc:102` | all |
| Hardware copper list (`COP1LC`, `COP2LC`, `LoadView` of a hand-built `cprlist`) | the list | Hardware p35, p44 | all |
| Direct hardware pointers: bitplane, sprite, audio, disk, blitter | the data | Hardware p119, p153, p184, p261, p278 | all |

## Not required

| API | Argument or field | Source | OS versions |
|---|---|---|---|
| `graphics` user copper list (`UCopList`, `CINIT`, `CWAIT`, `CMOVE`) | the list; the system builds the hardware list in `MrgCop` | Libraries p610; `graphics.doc:6613` | all |
| `intuition` `Border` | `XY` data | Libraries p245 | all |
| `intuition` `Image` | the structure itself | Libraries p235 | all |
| `graphics` `VSprite`, `Bob` | the structures themselves | Libraries p631, p643 | all |
| `graphics` `BltPattern` | `mask` | Libraries p602 | all |
| `graphics` `AllocSpriteDataA` | source bitmap planes | `graphics.doc:750` | V39 and later (function is V39) |
| `sound.datatype` `SDTA_Sample` | sample data | `sound_dtc.doc:75` | V40 and later; chip required before |
| `trackdisk.device` `CMD_READ`, `CMD_WRITE`, `TD_FORMAT` | `io_Data` | `trackdisk.doc:89`; Devices p316 | V36 and later, so every supported version |

## Allocated by the system

The caller cannot get these wrong: `AllocRaster`, `AllocBitMap` (V39),
`OpenScreen` and `OpenScreenTagList` bitmaps, `AllocSpriteDataA` (V39),
`AllocRemember` with `MEMF_CHIP`.

## Not documented

The sources above do not say. The hardware rule suggests an answer for some,
but nothing here is confirmed; each needs a test on Miggy1200 with the data
in fast RAM.

| API | Argument | Expectation |
|---|---|---|
| `graphics` `BltTemplate` | `source` | Likely required: the name and Libraries p605 describe a blit from caller memory. |
| `graphics` `BltBitMap` family | source and destination planes that are never displayed | Likely required for planar bitmaps on native chipsets. Whether any OS version falls back to the CPU is unknown. |
| `graphics` `SetAfPt` area pattern, `SetDrPt` | pattern words | Unknown. |
| `graphics` `InitArea` | vector buffer | Likely not required: coordinates read by the CPU. |
| `graphics` `QBlit`, `QBSBlit` | data a `bltnode` routine points the blitter at | Required by the hardware rule; the `bltnode` itself is unknown. |
| `graphics` `AddFont`, `Text` with a program-built `TextFont` | `tf_CharData` | Unknown. |
| `graphics` `WritePixelArray8`, `ReadPixelArray8` | chunky array, `temprp` planes | Autodoc examples allocate the array with `MEMF_PUBLIC`; the `temprp` planes are unknown. |
| `intuition` pointer class | `POINTERA_BitMap` planes | Autodoc is silent. |
| `scsi.device` `HD_SCSICMD` | `scsi_Data` | Devices p262 advises chip RAM "for absolute safety" with non-conforming drivers; not a requirement. |

## Conflicts between sources

Libraries p439 (Exec memory chapter) lists "copper lists" among data that
needs chip memory, and Libraries p610 says "User Copper lists do not have to
be in Chip RAM." Both hold: the first is about lists the Copper executes,
the second about `UCopList` input that `MrgCop` compiles.
