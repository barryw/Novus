# iffview

An IFF ILBM picture viewer and converter for AmigaOS 2.04 and later, written
in Rust with the Novus toolchain: for anyone who wants to look at, convert or
copy Amiga pictures, and for programmers who want to see the `amiga-sys` SDK
drive screens, menus, iffparse, ASL and data types from safe Rust.

![A 320 x 256 Mandelbrot picture of 32 colours on its own lores screen](screenshot.png)
`SYS:mandel.iff`, 320 x 256 in 5 planes, on a lores screen of its own; AmigaOS 3.2 under FS-UAE (A1200, 68020).

## Features

- Shows ILBM pictures of 1 to 8 bitplanes, half-brite and hold-and-modify
  included, on a screen of their own: in the display mode the `CAMG` chunk
  names, or one `BestModeIDA` picks (3.0 and later), or the old mode bits.
  The screen opens in the picture's colours, 24 bits from 3.0 on.
- Reads other picture formats through `datatypes.library` 39 or later.
- Scrolls a picture larger than its screen with the cursor keys or the View
  menu.
- Writes what the screen shows back out as a ByteRun1 ILBM: `Save As...` or
  `--save`, which also converts a data type picture to ILBM.
- `Edit > Copy` puts the same ILBM on the clipboard.
- Menus in the order and with the shortcuts of the Amiga Style Guide, drawn
  in pens chosen from the picture's palette so that they can be read.
- Requesters that fit the screen they are on (see below).
- `--info` prints what a file holds; `--selftest` tests the program on the
  machine it runs on.

## Using it

From the Shell:

```
iffview [FILE] [--info] [--save OUT.iff]
iffview --selftest
```

Without `FILE` an ASL file requester asks for one. `--info` prints the report
and does not show the picture; `--save OUT.iff` shows it, writes the part of
the screen that shows it to `OUT.iff` and quits. Errors go to the Shell with
return code 20.

```
> iffview SYS:demo.iff --info --save RAM:out.iff
SYS:demo.iff: IFF ILBM
  File size    40164 bytes
  Size         320 x 200 pixels at (0, 0)
  Page         320 x 200, pixel aspect 10:11
  Planes       5 (32 colours)
  Masking      none
  Body         40000 bytes, not compressed
  Palette      32 colours, 32 used by the display
  View mode    0x00000000 LORES (CAMG)
  Display      mode 0x00000000, chosen from CAMG
RAM:out.iff: 320 x 200 pixels, 5 planes, body 31220 bytes
```

On the picture's screen: the right mouse button has the menus; a click of
the left button, Esc or Q quits, and so does Ctrl-C in the Shell; T switches
the screen's title bar on and off; the cursor keys scroll by 16 pixels, by a
screenful with Shift.

| Menu | Item | Key | What it does | Ghosted when |
| --- | --- | --- | --- | --- |
| Project | Open... | O | Asks for a file and shows it on a screen of its own mode. | no `asl.library` |
| | Save As... | A | Asks for a name and writes what the screen shows as an ILBM. | no picture, `asl.library` or `iffparse.library` |
| | About... | | Name, version and the picture shown. | never |
| | Quit Iffview... | Q | Quits. | never |
| Edit | Copy | C | Puts what `Save As...` would write on the clipboard. | no picture, `iffparse.library` before 39, or no `clipboard.device` |
| View | Show Top Left | | Scrolls to the top left corner. | it is showing |
| | Show Centre | | Scrolls to the middle. | it is showing |
| | Information... | | What `--info` prints. | no picture |
| | Title Bar? | | The screen's title bar over the picture or behind it, as T does. | no picture |

A requester opens on the picture's screen when its text can be read there:
lines too wide for the screen are broken at spaces, measured in the screen's
font. A text that still does not fit (more lines than a requester takes, or
a word wider than the screen), or a palette without a colour that stands out
from colour 0, sends the requester to the default public screen, which comes
to the front until it is answered. `Information...` on a 320-pixel lores
screen is such a text:

![The Information requester, whole, on the public screen](information.png)
![The About requester, its lines broken to fit, on the 320 x 256 picture screen](about.png)

## Menus on screen

![The Project menu on a 32-colour picture whose colour 0 is blue, under FS-UAE on AmigaOS 3.2: bar and item pens are chosen from the palette](menus.png)

## Building

With the Novus toolchain as the compiler and `AMIGA_NDK` set to an NDK 3.2
directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/iffview` (about
300 KB). Minimum system: a 68020 and AmigaOS 2.04 with `iffparse.library` in
`LIBS:` to read ILBMs; `asl.library` is needed only to ask for a file.

The format code (ILBM, ByteRun1, layout, pens, requester text, command line)
also builds on the development machine, where its 16 unit tests run:

```
cargo test --target aarch64-apple-darwin
```

## Testing

`iffview --selftest` makes pictures in memory (1, 2, 4, 5, 6 and 8 planes,
odd widths, half-brite, hold-and-modify) and for each: saves and reloads it
through iffparse.library bit for bit; shows it on a real screen and reads
back the colour map and the pixels; grabs, saves and reloads the screen;
scrolls with synthetic key events; drives every menu command through the
handler a menu pick reaches (About and Information show real requesters that
a timer tick answers, Save As writes a file that reloads, Copy puts a clip
that reads back); checks ghosting, the checkmark, two chained picks and the
pens. Then the plain screen, six rounds with no memory lost, one picture
after another through `Open...`, the data type loader, and damaged files
that must be refused for the right reason.

Under emulation (FS-UAE, A1200 with a 68020; A3000 for 2.04), this build:

- Kickstart 3.2 with the 3.2 disk libraries: `PASS selftest (61 steps, 0
  skipped)`, `Copy` included.
- Kickstart 3.0, ROM only: `PASS selftest (35 steps, 12 skipped)`; the steps
  that need iffparse, asl or datatypes say so and are skipped.
- Kickstart 2.04, ROM only: `PASS selftest (35 steps, 12 skipped)`.

Probed by hand on 3.2 with real mouse and keyboard input: every menu opened
with the right button; Information (on the public screen, then OK),
About (on the picture's screen, wrapped, then OK), Copy (no error), Open
(the ASL requester on the lores screen, a name typed, the picture shown),
Save As (a name typed; the file opened again with Open), Show Centre, Show
Top Left, Title Bar? on and off; the keys T, cursor down and right, Esc and
Q; a left click on the picture, and Quit from the menu, both quit with
return code 0. Shift with the cursor keys was not tried by hand.

Miggy1200 (68020, AmigaOS 3.2.3), 2026-12-11 build: `--selftest` PASS,
65 steps, 0 skipped, return code 0.

## How it uses amiga-sys

The program is `#![deny(unsafe_code)]` except two modules. It shows:
screens opened with their palette and pens (`ScreenTag::Colors32`, `Colors`,
`Pens`), a backdrop window that owns its GadTools menu strip, IDCMP
messages, `ItemAddress`, `OnMenu`/`OffMenu` and `ResetMenuStrip`; iffparse on
files and on the clipboard (`OpenClipboard` moved into the IFF handle by
`InitIFFasClip`); the ASL file requester with typed `FileTag`s; blits from
the screen's bitmap (`Screen::bitmap`); text measured on a RastPort without
a bitmap (`InitRastPort(None)`, `OpenFont`, `TextLength`); `EasyRequestArgs`
on the picture's screen or a locked public screen.

`unsafe` blocks, before and after moving to the new safe L1 APIs:

| File | Before | After |
| --- | --- | --- |
| `src/chip.rs` | 12 and an `unsafe fn` | 7 and the same `unsafe fn` |
| `src/datatype.rs` | 10 and an `unsafe fn` | 7 |
| `src/clip.rs` | 3 | deleted |
| all others | 0 | 0 |

What went: the clipboard guard of `src/clip.rs`, `AslRequest` and the
reading of the `FileRequester`, `LoadRGB32`/`LoadRGB4` after the screen
opened, the screen's bitmap from its RastPort, an item's text pen and its
`NextSelect`. What is left, each with a `// SAFETY:` comment:

| Where | What | Why L1 has no safe form |
| --- | --- | --- |
| `chip.rs` `Planar::new` | reads the bitmap's `BytesPerRow` and `Planes` | plane rows are not lent by `BitMap` |
| `chip.rs` `row_pointer`, `row`, `row_mut` | a plane row as a byte slice | as above |
| `chip.rs` `standard` (`unsafe fn` and its block) | raw `GetBitMapAttr` and `BitMap::from_raw` for the data type's bitmap | a bitmap a library hands out can only be wrapped unsafely |
| `chip.rs` `registers`, `screen_palette` | `ViewPort.ColorMap` and `ColorMap::from_raw` | `Screen` lends no colour map (L1 gap; a `Screen::color_map` would remove both) |
| `datatype.rs` `load` | raw `NewDTObjectA` with `PDTA_Remap` false, then `DTObject::from_raw` | the safe `NewDTObjectA` takes only `DTA_GroupID` |
| `datatype.rs` `load` | `DoDTMethodA` (`DTM_PROCLAYOUT`), `GetDTAttrsA` | no safe methods for the picture class |
| `datatype.rs` `load` | the `BitMapHeader`, the bitmap, the `PDTA_CRegs` table | pointers the object owns |

## Limits

- Not tested: showing 8 planes (the test systems have no AGA), a data type
  other than ILBM's, AmigaOS 2.04 or 3.0 with their own disk libraries, a
  graphics card (its chunky screens are refused), running out of memory.
- The requester margins were measured with topaz 9 on lores and hires
  screens; another screen font is measured, but its margins are assumed to
  grow the same way.
- `Information...` does not fit a lores screen and always goes to the public
  screen there.
- The screen is the size of the mode's text overscan; `--save` writes only
  the part it shows.
- `Copy` writes, nothing pastes.
- The window is a borderless backdrop without a close gadget; with the title
  bar on, the top of the picture is under it.
- Only the first ILBM form of a file is read; `LIST`, `PROP`, colour cycling
  and `GRAB`, `DEST` and `SPRT` are ignored; 24-bit ILBMs are refused.
- If every colour of a picture is about as bright as the next, no pen makes
  the menus readable.
