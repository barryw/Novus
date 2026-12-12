# fontbook

A font browser and specimen printer for AmigaOS: every font on the system in
one list, its specimen, character map and details, and a picture or a text
list of them on disk. For Amiga users choosing a font, and for programmers
as a ReAction program written in Rust on `amiga-sys`.

![fontbook's window on the Workbench screen, Specimen tab](screenshot.png)
The Specimen tab of CGTimes at 30 points (the outline engine scales it), on
AmigaOS 3.2 in FS-UAE, emulated A1200.

## Features

- A list of every font family (`AvailFonts`: memory, disk, scaled and
  outline) with its sizes, kind and style. A click on a column title sorts
  by it; a second click reverses.
- Three tabs:
  - **Specimen**: the sample text at the chosen size in the styles ticked,
    the alphabet, and the sample at up to three of the family's other sizes.
  - **Character map**: all 256 characters; a click on one enlarges it
    (`BitMapScale`) beside its `tf_CharLoc`, `tf_CharSpace`, `tf_CharKern`.
  - **Details**: the `TextFont` fields, the `.font` file's entries, and for
    an outline font its `.otag` tags and one `bullet.library` glyph.
- Size by chooser (the sizes the font has), number (4 to 200) or slider
  (4 to 100); diskfont scales a bitmap font to a size it lacks. Bold,
  Italic and Underline checkboxes, and a sample text of up to 79 characters.
- Export writes the specimen as an IFF ILBM, 640 by 256 in the screen's
  depth and colours, to the File gadget's file (its button opens the ASL
  requester). Print list writes the catalogue beside it as `name.txt`.
- Iconify (title-bar gadget or menu) hides the window behind an AppIcon.
- Save Settings keeps the window's place and size in `ENV:fontbook.prefs`
  and `ENVARC:`; without it the icon's `LEFT`, `TOP`, `WIDTH` and `HEIGHT`
  tool types are used.

![The Character map tab](charmap.png)
The Character map tab of topaz 11, with `#` picked by a click: its cell is
marked and the glyph is enlarged beside what the font says about it.

## Using it

fontbook ships no icon; start it from the Shell:

```
fontbook                              ; opens the window (AmigaOS 3.2)
fontbook LIST                         ; prints the font catalogue
fontbook SPECIMEN <font> <size> <to>  ; writes a specimen as an ILBM picture
fontbook --selftest                   ; tests the program on this system
```

The window needs the ReAction classes of AmigaOS 3.2 (`window.class`,
`layout.gadget`, `listbrowser.gadget` 47). `LIST` works from 2.04 (fonts in
memory only without `diskfont.library`); `SPECIMEN` needs `iffparse.library`.
A missing class or library is named and the program returns 10. The close
gadget, Quit or Ctrl-C end it. The shell commands switch the "Please insert
volume" requester off. Shortcuts are Right-Amiga and the letter.

| Menu | Item | Key | What it does | Ghosted when |
| --- | --- | --- | --- | --- |
| Project | Save As... | A | asks for a file name (the File gadget's requester) and exports the specimen to it | no font is selected, or there is no `iffparse.library` |
| | Print | P | writes the font list beside the export file, as `name.txt` | no font is selected |
| | About... | | name and version in a requester | |
| | Quit Fontbook... | Q | quits; there is nothing unsaved to ask about | |
| View | Specimen, Character Map, Details | 1 2 3 | picks the tab; the one shown is checked | |
| | Bold, Italic, Underline | | toggles the style; checked while it is on | |
| | Sort By > Family, Sizes, Kind, Style | | sorts the list by that column; the column is checked | |
| | Sort By > Reversed | | toggles the direction of the sort | |
| | Iconify | I | hides the window behind an AppIcon | no `workbench.library` or `icon.library` |
| Settings | Save Settings | | saves the window's place and size | |

Menus and gadgets follow each other both ways (tab, styles, sort column).
Several items picked in one go all run.

![Project > Save As... with the ASL file requester](filereq.png)
The File gadget's button opens the ASL requester in save mode on
`RAM:specimen.iff`; Project > Save As... opens the same one.

## Menus on screen

![Each menu pulled down under FS-UAE on AmigaOS 3.2](menus.png)

Each menu pulled down under FS-UAE on AmigaOS 3.2 (an earlier build; the
menus have not changed since).

## Building

For AmigaOS, with the Novus toolchain as the compiler and `AMIGA_NDK` set to
an NDK 3.2 directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/fontbook`. Host
tests cover the parts that need no Amiga (`AvailFonts` decoding, families,
metric tables, `.otag`, snapshots, ByteRun1, `BMHD`, the command line):
`cargo test --target aarch64-apple-darwin` with a stable toolchain (10 pass).

## Testing

`--selftest` lists the fonts (topaz 8 and 9, and disk fonts if there is a
`diskfont.library`), checks every family's metric tables at one size, draws
each page off screen (pixels inside, an untouched margin) and asks the
outline engine for a glyph. Then it works the real window without a user:
the event loop ending on Ctrl-C, every tab, list row, size gadget, checkbox
and the sample text, a character-map cell, every menu command by its menu
number with ghosting and checkmarks after each, an `IDCMP_MENUPICK` put at
the window's port, two picks chained by `NextSelect`, sorting, Save
Settings, a resize, closing and reopening as Iconify does, Export and Print.
It ends with the fonts' accessor counts and four more rounds of pages and
window, the last of which must leave no less memory free than the lower of
the two before it. About... prints its text; Save As... takes the file name
as it stands.

Results of this build under FS-UAE (A1200 68020; A3000 for 2.04):

| System | `--selftest` |
| --- | --- |
| Kickstart 3.2, AmigaOS 3.2 disk: 97 fonts in 40 families | PASS, rc 0, 30 steps; no AppIcon (Workbench not loaded) |
| Kickstart 3.0, ROM only: topaz 8 and 9 | PASS, rc 0, 8 steps; skipped with their reasons: disk fonts (no `diskfont.library`), outline engine (no outline font), window (no `window.class` 47), export (no `iffparse.library`) |
| Kickstart 2.04, ROM only | PASS, rc 0, 8 steps; the same four skips |

Free memory was the same after each repeated round on all three. On 3.0
and 2.04 `LIST` prints topaz, `SPECIMEN` stops with rc 10 because
`iffparse.library` is missing, and the window stops with rc 10 because
`window.class` 47 is missing. The probe below ran only on 3.2.

Real input on 3.2 (mouse clicks, menus picked with the mouse, keys typed
at normal speed), each checked on a screenshot: list rows, the three tabs,
character-map cells, the Bold checkbox (View > Bold followed), the size
chooser, the slider's track, 30 typed into the size field, a new sample
text, the Kind and Family titles twice each (sorted, then reversed), View >
Character Map, View > Sort By > Reversed, the File gadget's requester
(Escape), Project > Save As... (OK wrote `RAM:specimen.iff`), Export, Print
list (`RAM:specimen.txt`), the iconify gadget (no Workbench: the Shell
message) and Project > Quit Fontbook... (rc 0).

It found one defect, now fixed: a click on the page did nothing, because
`space.gadget` reports clicks only to its ICA_TARGET (no `WMHI_GADGETUP`).
The space is now read-only and the window's `IDCMP_MOUSEBUTTONS` press is
placed on the page. The self-test calls `click` directly, below that path.

Miggy1200 (68020, AmigaOS 3.2.3), 2026-12-11 build: `--selftest` PASS,
return code 0.

## How it uses amiga-sys

L1 areas used: BOOPSI objects and ReAction classes through
`intuition::Object` (window, layout, listbrowser with columns and its own
sort, clicktab, chooser, integer, slider, checkbox, string, getfile, space,
button, label, bevel); GadTools menus on a window.class window; AppIcons
through `wb::AppPort`; diskfont; `AllocBitMap` or `InitBitMap`; the
`bullet.library` engine; iffparse; DOS variables; icon tool types.

`unsafe` blocks, before and after the move to the new safe L1 APIs:

| File | Before | After |
| --- | --- | --- |
| `src/boopsi.rs` | 18 | 0 |
| `src/sys.rs` | 22 | 13 |
| the other six files | none | none |

Gone: the hand-made ReAction toolkit (raw `NewObjectA`, `SetGadgetAttrsA`,
`GetAttr`, `CallHookPkt` methods, label lists freed by hand, a `borrow_raw`
window guard), as the window object owns its gadgets, texts, lists, port
and window; the raw AppIcon, designed-size `OpenDiskFont`, bitmap field
reads, `NextSelect` write, `Signal` to its own task (now `SetSignal`), and
the `pr_WindowPtr` writes (now `amiga_sys::dos::without_requesters`).

What is left, and why `amiga-sys` has no safe form for it:

| Where | Blocks | What | Why |
| --- | --- | --- | --- |
| `memory_fonts` | 1 | walking `GfxBase->TextFonts` under `Forbid` | no safe walker for the system font list |
| `open_font` | 1 | `OpenDiskFont` of a scaled size and its `TextFont` guard | the safe method opens designed sizes only (the scaler fails at sizes it does not refuse) |
| `metrics` | 1 | `tf_CharLoc`, `tf_CharSpace`, `tf_CharKern` | no accessor for a font's glyph tables |
| `font_contents` | 1 | the entries after a `FontContentsHeader` | the guard gives the count, not the entries |
| `picture` | 1 | the rows of each bitplane | no safe access to plane memory |
| `scale` | 1 | `BitMapScale` and `ScalerDiv` | contract vectors; the sizes are checked first |
| `palette` | 1 | the screen's `ColorMap` for `GetRGB4` | no accessor for a screen's colour map |
| `with_menu_pick` (self-test) | 3 | a zeroed `ExtIntuiMessage`, `PutMsg` to the window's port, taking it back | only a user makes an `IDCMP_MENUPICK`; no method sends a window an event |
| `engine_glyph` | 3 | `SetInfoA`, `ObtainInfoA`, reading the `GlyphMap` and `ReleaseInfoA` | contract vectors of the outline engine |

## Limits

- A bitmap font is opened only at a size it has unless a size is typed or
  the slider moved; then diskfont scales it.
- A page is drawn off screen and copied into the window: the render hook of
  `space.gadget` needs a callback with arguments in registers.
- The character map draws each character with `Text`: missing ones show
  the default glyph, tall ones overlap (CGTimes 30). A line taller than the
  page is not drawn: CGTimes 200 shows only its caption and no glyphs.
- A click on a column title sorts twice, by the gadget and then by the
  program, which keeps the direction the menu shows. Sizes sort as text.
- The outline engine is asked for one glyph at 72 dots an inch; kerning
  pairs and the width list are not shown.
- There is no Edit menu. Print writes a text file; nothing goes to a
  printer. Quit Fontbook... has the guide's dots but asks nothing.
- Without Workbench, Iconify beeps and says why in the Shell.
- Not tested: keyboard shortcuts, screens other than 640 by 256, starting
  from Workbench, Iconify with Workbench running (the AppIcon and its
  double click), real hardware.
