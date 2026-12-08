# iffview

An IFF ILBM picture viewer and converter for AmigaOS, written in Rust with
the Novus toolchain. It parses ILBM files with `iffparse.library`, shows
them on an Intuition screen of their own in the display mode they ask for,
reads any other picture format through `datatypes.library`, and writes what
is on the screen back out as a ByteRun1-compressed ILBM, to a file or to the
clipboard. Its menus follow the Amiga User Interface Style Guide.

It is a Novus showcase for the L1 SDK: an ordinary `std` Rust program, about
3,600 lines, that talks to AmigaOS only through the `amiga-sys` crate and
builds to a 280 KB executable for a 68020 or better.

Minimum system: AmigaOS 2.04 (Kickstart 37) with `iffparse.library` in
`LIBS:`. Without `iffparse.library` it reads nothing as an ILBM and says so.
On AmigaOS 3.0 and later it also uses `BestModeIDA`, `AllocBitMap`, 24-bit
colours (`LoadRGB32`) and, with `datatypes.library` 39, every picture data
type installed. `asl.library` is needed only to ask for a file, and
`clipboard.device` with `iffparse.library` 39 only to copy; the menu items
that need what the system lacks are ghosted.

## Run

```
iffview [FILE] [--info] [--save OUT.iff]
iffview --selftest
```

- `iffview picture.iff` shows the picture. The right mouse button has the
  menus (below). A click of the left button, Esc or Q quits; Ctrl-C in the
  shell does too. T switches the screen's title bar on and off. The cursor
  keys scroll a picture larger than the screen by 16 pixels, by a screenful
  with Shift.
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

## Menus

A `NewMenu` array, `CreateMenusA`, `LayoutMenusA` and `SetMenuStrip`, as in
C, with the new look from AmigaOS 3.0. Each picture has a screen of its own
mode, so each has menus made anew for it.

| Menu | Item | Key | What it does | Ghosted when |
| --- | --- | --- | --- | --- |
| Project | Open... | O | Asks for a file with the ASL requester, reads it, closes the screen and shows the new picture on a screen of its mode. A file that cannot be read leaves the picture as it is. | there is no `asl.library` |
| | Save As... | A | Asks for a name and writes the part of the screen that shows the picture as an ILBM. | no picture; no `asl.library` or `iffparse.library` |
| | About... | | Name, version, and the picture's name, kind, size and display mode. | never |
| | Quit Iffview... | Q | Quits. | never |
| Edit | Copy | C | Puts what `Save As...` would write on the clipboard, as an ILBM. | no picture; `iffparse.library` older than 39 or no `clipboard.device` |
| View | Show Top Left | | Scrolls to the picture's top left corner. | the top left corner is showing |
| | Show Centre | | Scrolls to the picture's middle. | the middle is showing |
| | Information... | | What `--info` prints. | no picture |
| | Title Bar? | | A checkmark item: the screen's title bar over the picture, or behind it. The T key does the same, and the checkmark follows it. | no picture |

A picture that fits its screen has its top left corner and its middle
showing, so both scroll items are ghosted for it; for a larger one they
change as it is scrolled, by the menu or by the cursor keys. "No picture" is
the plain screen left when a picture opened with `Open...` cannot be shown
(too many bitplanes for the chip set, no chip memory); its title bar says so
and a requester says why.

Where the Style Guide is followed, and where it is silent or was not applied:

- Order and shortcuts are the guide's: Project, Edit, then the program's own
  menu; O, A, Q and C. There is no Settings menu: the one setting, the title
  bar, is not kept between runs, so it sits in View as a checkmark item.
- `Quit Iffview...` carries the guide's ellipsis, but it never asks: the
  guide has Quit ask only about unsaved work, and a viewer has none.
- The guide gives the View items no shortcuts, and they have none.
- Several items picked in one go are all carried out, in order, until one
  ends the show (`Quit`, or `Open...` when it has read a picture).
- The keys the program had are kept: none is a Right-Amiga shortcut.

The menus are drawn in the picture's own colours, which nothing promises
are readable, so the screen is opened with pens chosen from the palette
(`src/legible.rs`, `ScreenTag::Pens`):

- A dark and a light pen: the two registers furthest apart in brightness.
  Intuition marks the item under the pointer by complementing it, so of the
  pairs at least 80 of 255 apart the one whose complements (the pens with
  every bit inverted) are furthest apart as well is taken; a pair of pens
  that are each other's complement swaps exactly.
- The bar and the panels are the light pen, the titles, the items
  (`GTMN_FrontPen`), the bar's trim, the checkmark and the Amiga-key symbol
  the dark one: `BARBLOCKPEN`, `BARDETAILPEN` and `BARTRIMPEN` from
  Intuition 39, and for Intuition 37, which draws menus in the window's own
  two pens, `SA_DetailPen`/`SA_BlockPen` and `WA_DetailPen`/`WA_BlockPen`.
- `TEXTPEN` is the register furthest from colour 0, which every window is
  cleared to; `SHINEPEN` and `SHADOWPEN` are the light and the dark pen;
  `FILLPEN` is a third register at least 40 from both, with `FILLTEXTPEN`
  the one of the two that stands out more on it.
- In hold-and-modify only the 16 (or 64) base registers are candidates: a
  pen shows its register as it is, whatever the pixels beside it hold. In
  half-brite the 32 registers are, and the half-bright colours count as
  their complements.

Requesters open on the picture's screen when the text pen is at least 80 of
255 apart from colour 0, in every mode; only for a palette without such a
colour do they go to the default public screen, which comes to the front
for them. The plain screen without a picture keeps the system's pens.

A click of the left button still quits, the right button never does. The
click that makes the window active again, after a visit to another screen,
is not taken for a click on the picture, so the menus can be reached.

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
| `src/legible.rs` | The pen that stands out, a screen's pens from its palette, requester texts; unit tests | none |
| `src/iff.rs` | Reading and writing ILBM with iffparse.library, files and clipboard | none |
| `src/menu.rs` | The `NewMenu` array, the commands and their menu numbers | none |
| `src/display.rs` | Display mode, pens, screen, window and its menu strip, ghosting, events, grabbing the screen | none |
| `src/session.rs` | Menu commands, requesters, the event loop, one picture after another | none |
| `src/selftest.rs` | `--selftest` | none |
| `src/sys.rs`, `src/main.rs` | The libraries; the command line | none |
| `src/chip.rs` | Bitplane rows, the screen's bitmap, colour registers, two menu helpers for the self test | 12 blocks |
| `src/datatype.rs` | datatypes.library pictures, the ASL requester | 10 blocks |
| `src/clip.rs` | A guard for iffparse.library's clipboard handle | 3 blocks |

The crate is `#![deny(unsafe_code)]`; the three modules at the bottom are
the exceptions, and what they offer the rest is safe.

## What it shows of the SDK

Each library is a typed handle (`amiga_sys::Graphics`, `Iffparse`, ...) and
each vector a method under its NDK name. The vectors this program calls:

| Library | Safe methods | `unsafe` methods |
| --- | --- | --- |
| iffparse | `AllocIFF`, `InitIFFasDOS`, `OpenIFF`, `PropChunks`, `StopChunk`, `StopOnExit`, `ParseIFF`, `FindProp`, `CurrentChunk`, `ReadChunkBytes`, `PushChunk`, `WriteChunkBytes`, `PopChunk`, `CloseIFF`, `FreeIFF` (drop) | `OpenClipboard`, `InitIFFasClip`, `CloseClipboard` |
| gadtools | `GetVisualInfoA`, `FreeVisualInfo` (drop), `CreateMenusA`, `LayoutMenusA`, `FreeMenus` (drop) | |
| dos | `Open`, `Close`, `Write`, `ExamineFH`, `Lock`, `UnLock` (drop), `DeleteFile`, `IoErr`, `Fault`, `AddPart`, `CheckSignal`, `Delay` | |
| graphics | `InitBitMap`, `AllocBitMap`, `FreeBitMap` (drop), `GetBitMapAttr`, `BltBitMap`, `BltBitMapRastPort`, `WaitBlit`, `ReadPixel`, `FindDisplayInfo`, `ModeNotAvailable`, `GetDisplayInfoData`, `BestModeIDA`, `GetRGB4`, `GetRGB32` | `LoadRGB4`, `LoadRGB32`, raw `GetBitMapAttr` |
| intuition | `OpenScreenTagList`, `CloseScreen` (drop), `OpenWindowTagList`, `CloseWindow` (drop), `SetMenuStrip`, `ResetMenuStrip`, `ClearMenuStrip` (drop), `OnMenu`, `OffMenu`, `ItemAddress`, `ShowTitle`, `GetScreenDrawInfo`, `FreeScreenDrawInfo` (drop), `EasyRequestArgs`, `LockPubScreen`, `UnlockPubScreen` (drop), `ScreenToFront`, `ActivateWindow`; `Window::get_msg` for IDCMP, `Window::rport` for drawing | |
| exec | `Wait`, `SetSignal`, `AvailMem` | |
| asl | `AllocAslRequest`, `FreeAslRequest` (drop) | `AslRequest` |
| datatypes | `ObtainDataTypeA`, `ReleaseDataType` (drop), `GetDTString`, `DisposeDTObject` (drop) | raw `NewDTObjectA`, `DoDTMethodA`, `GetDTAttrsA` |
| utility | `Stricmp` | |

That is 74 vectors through safe methods and 10 through `unsafe` ones. All
of GadTools and all of Intuition's menu vectors are safe calls: the menus
are made, laid out, attached, ghosted, read and freed without `unsafe`.

The 25 `unsafe` blocks:

- 20 are as before the menus: 7 calls (`LoadRGB4`, `LoadRGB32`, raw
  `GetBitMapAttr`, `AslRequest`, raw `NewDTObjectA`, `DoDTMethodA`,
  `GetDTAttrsA`), three guards made from pointers the system owns
  (`BitMap::from_raw` for the screen's and the data type's bitmap,
  `ColorMap::from_raw` for the screen's, `DTObject::from_raw`), and reads of system structures: the rows
  of a bitmap's planes, `ViewPort.ColorMap`, the `FileRequester`'s strings
  and the picture class's colour table.
- 3 make the clipboard guard of `src/clip.rs`: `OpenClipboard`,
  `InitIFFasClip` with `iff_Stream` set (and `Handle::from_raw`, since a
  handle from the safe `AllocIFF` cannot be given a clipboard), and
  `CloseClipboard`.
- 2 serve the self test alone: reading the pen of an item's `IntuiText`, to
  see that GadTools took the pen asked for, and writing an item's
  `NextSelect`, which otherwise only a user's multiple selection sets.

Each has a `// SAFETY:` comment that answers the method's contract; the two
of the self test and the three of the clipboard are marked `// L1 gap:`. The window's RastPort
(`Window::rport`) and `ActivateWindow` need none any more.

What the types do here: the IFF handle borrows its file, so the file cannot
be closed first; the window borrows its screen; the `VisualInfo` borrows the
screen and the menus borrow the `VisualInfo` and the `NewMenu` array; the
window owns its menu strip: `SetMenuStrip` moves the menus in and
`ClearMenuStrip` hands them back, so they cannot be changed or freed while
they are attached, and the program is one struct with `&mut self` methods;
an IDCMP message is replied when it goes out of scope; `BestModeIDA`, `LoadRGB32` and `AllocBitMap`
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
- With the title bar switched on, the top of the picture is under it.
- `Copy` writes, nothing pastes. A clip that could not be written whole is
  left on the clipboard as far as it got.
- On a hold-and-modify screen the menus are drawn in the 16 base colours,
  but the picture to their right smears while they are open, and an item
  complemented by Intuition 37 shows no colour of the palette.
- If every colour of a picture is about as bright as the next, no pen makes
  the menus readable.
- The pens are chosen from the palette as the file has it; a chip set that
  shows four bits of each component can bring two colours a little closer.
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
real event loop with a Ctrl-C signal.

On each of those screens it then tests the menus, with the strip attached to
the real window and every command driven through the handler an
`IDCMP_MENUPICK` reaches, with the menu number `FULLMENUNUM` gives:

- every item is found at its menu number by `ItemAddress`, carries its
  command, and is written in the pen that was asked for; bars and numbers
  beyond the menus give no command;
- the pens of the bar and of its titles, read back from the screen's
  `DrawInfo` (`BARBLOCKPEN` and `BARDETAILPEN` from Intuition 39, `BLOCKPEN`
  and `DETAILPEN` before), differ, the items' pen is the titles', and the
  colours the two show, read back from the colour map, are at least 80 of
  255 apart, or as far as the screen's colours go where none are;
- with the title bar on, which Intuition draws in the same pens, the left
  half of the bar is read back from the screen's bitmap: most of it is the
  bar's pen and the title is in the titles' pen;
- the `ITEMENABLED` flag of every item is what the system and the picture
  call for, and for the scroll items follows the picture as it is scrolled
  by menu and by key, ghosted and woken again;
- `About...` and `Information...` show real requesters, which a timer tick
  ends in place of a user; `Save As...` writes a file that reloads as the
  screen; `Copy` puts a clip on the clipboard that reads back as the screen;
  `Open...` reads a file and refuses a missing one; ghosted commands do
  nothing; `Quit` quits; leaving the menus without a pick does not;
- two items chained through `NextSelect` are both carried out;
- the T key switches the title bar, the strip is cleared, changed and reset,
  and the `CHECKED` flag has followed, on and off; what is grabbed with the
  title bar on is still the picture;
- the window is the active one after its requesters, and the click that
  activates it does not quit.

Then: the plain screen without a picture (six items ghosted and idle, its
pens and title bar read back the same way); six
screens opened and closed with menus made, attached, updated, reset and
freed, with `AvailMem` equal before and after; and one picture after
another through `Open...` (four screens, one of them the
plain screen for a picture of eight planes, the title bar's setting carried
from each to the next). It loads two of the files again through
datatypes.library and compares pixels and colours. Then it writes files
byte by byte, without iffparse, and checks that the sound ones load and
that each damaged one is refused for the right reason. It prints a line for
each step and `PASS selftest` or `FAIL selftest: why`.

Results seen, all under emulation (FS-UAE), none on real hardware. Nobody
has looked at the screen since the pens were chosen: the menu bar, its
panels, the complemented item, the checkmark and the Amiga-key symbol have
not been seen or read back, only the pens in the system's structures and
the pixels of the screen's title bar. That Intuition 37 complements every
plane of an item, and what Intuition 39 and 47 complement, is not measured.

- A1200, Kickstart 3.2 with the AmigaOS 3.2 disk libraries (graphics 47,
  intuition 47, gadtools 47, iffparse 45, asl 47, datatypes 47): `PASS
  selftest (61 steps, 0 skipped)`. The test system has no
  `clipboard.device`, so `Copy` is ghosted there and tested as such; with
  `clipboard.device` 47.1 put beside the program, `PASS selftest (61 steps,
  0 skipped)` with `Copy` writing and the clip read back on all six screens
  (seen before the window owned its menus; not run again since).
- A1200, Kickstart 3.0 from ROM alone (graphics 39, intuition 39, no disk
  libraries): `PASS selftest (35 steps, 12 skipped)`. Every display and menu
  step runs; `Open...`, `Save As...` and `Copy` are ghosted and tested as
  such; the steps that need iffparse, asl or datatypes are skipped and say
  so. `iffview FILE` refuses with a message and return code 20.
- A3000, Kickstart 2.04 from ROM alone (graphics 37, intuition 37): the
  same, `PASS selftest (35 steps, 12 skipped)`, with the old look of menus,
  through `InitBitMap`, `LoadRGB4` and the mode bits.
- In all three the 8-plane picture is saved and reloaded but not shown: the
  test systems run no `SetPatch`, so AGA is not enabled, the display
  database reports 5 planes at most, and the program refuses with that
  message, or after `Open...` shows the plain screen. Showing 8 planes has
  not been tested.
- In all three the bar and title pens read back were the ones chosen, 104
  to 216 of 255 apart, on the screens of 2, 4 and 5 planes, half-brite and
  hold-and-modify, and the title bar's pixels were of those two pens; their
  requesters opened on the picture's screen. The 1-plane picture has two
  dark greens, 55 apart: its bar is in those, and its requesters went to
  the public screen. The plain screen had the system's pens 0 on 1, 170
  apart.
- On the 3.2 system `iffview demo.iff --info --save RAM:out.iff` showed a
  320 x 200 picture of 5 planes whose colours run from blue to yellow; for
  that palette the unit test has the pens: dark 0, light 31 (137 apart, each
  the other's complement), fill 9, text 31.
- On the 3.2 system, with real files (before the window owned its menus;
  not run again since): two ILBMs of the AmigaOS 3.2
  backdrops (64 x 64 in 1 plane with a transparent colour, 640 x 512 in 3
  planes, both `CAMG` 0x29004) were reported, shown, saved with `--save`
  and the copies read back; an 8-plane ILBM, a text file, a missing file
  and `--save` onto the source were refused with return code 20.
- Not tested: a user. No real `IDCMP_MENUPICK`, key or click has reached the
  program; the ASL requester has not been on screen (the test answers for
  it); Intuition's own switching of the checkmark, and the time stamps that
  tell the activating click, are taken from the documentation. Nor:
  AmigaOS 2.04 or 3.0 with their own disk libraries, a picture through a
  data type other than ILBM's since the menus were added, and running out
  of memory.
- `cargo test` on the development machine: 15 tests pass.

## Menus on screen

![The Project menu on a 32-colour picture whose colour 0 is blue, under FS-UAE on AmigaOS 3.2: bar and item pens are chosen from the palette](menus.png)
