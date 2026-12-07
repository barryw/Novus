# iffview

An IFF ILBM picture viewer and converter for AmigaOS, written in Rust with
the Novus toolchain. It parses ILBM files with `iffparse.library`, shows
them on an Intuition screen of their own in the display mode they ask for,
reads any other picture format through `datatypes.library`, and writes what
is on the screen back out as a ByteRun1-compressed ILBM.

It is a Novus showcase for the L1 SDK: an ordinary `std` Rust program, about
2,300 lines, that talks to AmigaOS only through the `amiga-sys` crate and
builds to a 189 KB executable for a 68020 or better.

Minimum system: AmigaOS 2.04 (Kickstart 37) with `iffparse.library` in
`LIBS:`. Without `iffparse.library` it reads nothing as an ILBM and says so.
On AmigaOS 3.0 and later it also uses `BestModeIDA`, `AllocBitMap`, 24-bit
colours (`LoadRGB32`) and, with `datatypes.library` 39, every picture data
type installed. `asl.library` is needed only to ask for a file.

## Run

```
iffview [FILE] [--info] [--save OUT.iff]
iffview --selftest
```

- `iffview picture.iff` shows the picture. A click, Esc or Q quits; Ctrl-C
  in the shell does too. The cursor keys scroll a picture larger than the
  screen by 16 pixels, by a screenful with Shift.
- Without `FILE`, an ASL file requester asks for one.
- `--info` prints what the file holds (size, planes, masking, compression,
  palette, view mode, and the display mode that would be used) and does not
  show it.
- `--save OUT.iff` shows the picture, copies the part of the screen's
  bitmap that shows it, with the screen's colours and mode, into `OUT.iff`,
  and quits. With a GIF, BMP, PNG or JPEG as `FILE` this converts to ILBM.
- `--selftest` tests the program on the machine it runs on; see below.

```
> iffview hd.iff --info
hd.iff: IFF ILBM
  File size    9174 bytes
  Size         600 x 228 pixels at (0, 0)
  Page         800 x 600, pixel aspect 1:1
  Planes       2 (4 colours)
  Masking      none
  Body         9002 bytes ByteRun1, 34656 unpacked (25%)
  Palette      4 colours, 4 used by the display
  View mode    0x50021000 LORES (CAMG)
  Display      mode 0x00029000, chosen from BestModeIDA
```

The display mode is the one the `CAMG` chunk names when this machine has it
and it shows enough planes. Otherwise, from graphics.library 39,
`BestModeIDA` picks one for the picture's size, depth and kind (hold-and-
modify, half-brite); before that, the old mode bits the size suggests on the
default monitor. A mask plane is skipped; half-brite and hold-and-modify
pictures are shown as such.

## Build

For AmigaOS, with the Novus toolchain as the compiler and `AMIGA_NDK` set to
an NDK 3.2 directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/iffview`.

The format code (header, ByteRun1, colour map, view mode, layout, command
line) also builds on the development machine, where its unit tests run:

```
cargo test --target aarch64-apple-darwin
```

## Layout

| File | Contents | `unsafe` |
| --- | --- | --- |
| `src/ilbm.rs` | `BMHD`, `CMAP`, `CAMG`, ByteRun1, a picture as bitplane rows; unit tests | none |
| `src/layout.rs` | Centring and scrolling; unit tests | none |
| `src/iff.rs` | Reading and writing ILBM files with iffparse.library | none |
| `src/display.rs` | Display mode, screen, window, events, grabbing the screen | none |
| `src/selftest.rs` | `--selftest` | none |
| `src/sys.rs`, `src/main.rs` | The libraries; the command line | none |
| `src/chip.rs` | Bitplane rows, the screen's bitmap and RastPort, colour registers | 11 blocks |
| `src/datatype.rs` | datatypes.library pictures, the ASL requester | 10 blocks |

The crate is `#![deny(unsafe_code)]`; the two modules at the bottom are the
exceptions, and what they offer the rest is safe.

## What it shows of the SDK

Each library is a typed handle (`amiga_sys::Graphics`, `Iffparse`, ...) and
each vector a method under its NDK name. The vectors this program calls:

| Library | Safe methods | `unsafe` methods |
| --- | --- | --- |
| iffparse | `AllocIFF`, `InitIFFasDOS`, `OpenIFF`, `PropChunks`, `StopChunk`, `StopOnExit`, `ParseIFF`, `FindProp`, `CurrentChunk`, `ReadChunkBytes`, `PushChunk`, `WriteChunkBytes`, `PopChunk`, `CloseIFF`, `FreeIFF` (drop) | |
| dos | `Open`, `Close`, `Write`, `ExamineFH`, `Lock`, `UnLock` (drop), `DeleteFile`, `IoErr`, `Fault`, `AddPart`, `CheckSignal`, `Delay` | |
| graphics | `InitBitMap`, `AllocBitMap`, `FreeBitMap` (drop), `GetBitMapAttr`, `BltBitMap`, `BltBitMapRastPort`, `WaitBlit`, `ReadPixel`, `FindDisplayInfo`, `ModeNotAvailable`, `GetDisplayInfoData`, `BestModeIDA`, `GetRGB4`, `GetRGB32` | `LoadRGB4`, `LoadRGB32`, raw `GetBitMapAttr` |
| intuition | `OpenScreenTagList`, `CloseScreen` (drop), `OpenWindowTagList`, `CloseWindow` (drop); `Window::get_msg` for IDCMP | |
| exec | `Wait`, `SetSignal` | |
| asl | `AllocAslRequest`, `FreeAslRequest` (drop) | `AslRequest` |
| datatypes | `ObtainDataTypeA`, `ReleaseDataType` (drop), `GetDTString`, `DisposeDTObject` (drop) | raw `NewDTObjectA`, `DoDTMethodA`, `GetDTAttrsA` |
| utility | `Stricmp` | |

That is 54 vectors through safe methods and 7 through `unsafe` ones. The 21
`unsafe` blocks are those 7 calls, four guards made from pointers the
system owns (`BitMap::from_raw` for the screen's and the data type's bitmap,
`RastPort::from_raw` for the window's, `ColorMap::from_raw` for the
screen's, `DTObject::from_raw`), and reads of system structures: the rows
of a bitmap's planes, `ViewPort.ColorMap`, the `FileRequester`'s strings and
the picture class's colour table. Each has a `// SAFETY:` comment that
answers the method's contract.

What the types do here: the IFF handle borrows its file, so the file cannot
be closed first; the window borrows its screen; an IDCMP message is replied
when it goes out of scope; `BestModeIDA`, `LoadRGB32` and `AllocBitMap`
exist only on the value `gfx.v39()` returns, so calling them on Kickstart
2.04 does not compile.

## Limits

- Pictures of 1 to 8 bitplanes. 24-bit ILBMs are refused; through a data
  type they arrive as the picture class reduces them.
- The screen is the size of the mode's text overscan. A larger picture is
  scrolled by copying, not by a larger screen, so `--save` writes only the
  part the screen shows.
- `--save` always packs with ByteRun1, which makes a very narrow picture a
  little larger than it would be unpacked.
- The window has no close gadget: it is a borderless backdrop.
- Only the first ILBM form of a file is read; `LIST` and `PROP` defaults,
  colour cycling (`CRNG`, `CCRT`) and the `GRAB`, `DEST` and `SPRT` chunks
  are ignored. PBM (`FORM PBM `) files go to the data types.
- A graphics card's chunky screens are refused (`the screen's bitmap is not
  made of bitplanes`).

## Test

`iffview --selftest` makes pictures in memory (1, 2, 4, 5, 6 and 8 planes,
odd widths, half-brite and hold-and-modify), and for each: saves it through
iffparse.library, reloads it and compares it bit for bit; shows it on a real
screen; compares the screen's colour map with the palette and reads pixels
back from the window with `ReadPixel`; grabs the screen's bitmap, saves,
reloads and compares that; scrolls the one larger than its screen with
synthetic cursor key events and checks the display followed; and ends the
real event loop with a Ctrl-C signal. It loads two of the files again
through datatypes.library and compares pixels and colours. Then it writes
files byte by byte, without iffparse, and checks that the sound ones load
and that each damaged one (truncated, `BMHD` with 0 or 24 planes, unknown
compression, short or missing `BMHD`, missing `BODY`, a sound file, a text
file, an empty file, a missing file) is refused for the right reason. It
prints a line for each step and `PASS selftest` or `FAIL selftest: why`.

Results seen, all under emulation (FS-UAE), none yet on real hardware:

- A1200, Kickstart 3.2 with the AmigaOS 3.2 disk libraries (graphics 47,
  iffparse 45, asl 47, datatypes 47): `PASS selftest (40 steps, 0 skipped)`.
- A1200, Kickstart 3.0 from ROM alone (graphics 39, no disk libraries):
  `PASS selftest (15 steps, 11 skipped)`. Every display step runs; the
  steps that need iffparse, asl or datatypes are skipped and say so.
  `iffview FILE` refuses with a message and return code 20.
- A3000, Kickstart 2.04 from ROM alone (graphics 37): the same, `PASS
  selftest (15 steps, 11 skipped)`, through `InitBitMap`, `LoadRGB4` and the
  mode bits instead of `AllocBitMap`, `LoadRGB32` and `BestModeIDA`.
- In all three the 8-plane picture is saved and reloaded but not shown: the
  test systems run no `SetPatch`, so AGA is not enabled, the display
  database reports 5 planes at most, and the step checks that the program
  refuses with that message. Showing 8 planes has not been tested.
- On the 3.2 system, with real files: an ILBM from the AmigaOS 3.2 help
  (600 x 228, `CAMG` naming a mode the machine lacks) and one with a
  transparent colour and no `CAMG` were reported, shown, saved and the
  copies read back; a 16-colour BMP was read through its data type, saved as
  an ILBM and read back; a text file, a missing file and `--save` onto the
  source were refused with return code 20.
- Not tested: the ASL requester on screen (it needs a user; the test only
  allocates it), waiting for a real click or key, AmigaOS 2.04 or 3.0 with
  their own `iffparse.library` on disk, and running out of memory.
- `cargo test` on the development machine: 12 tests pass.
