# fontbook

A font browser and specimen printer for AmigaOS, written in Rust with the
Novus toolchain. Its window is built entirely from the ReAction classes of
AmigaOS 3.2; its shell commands work from AmigaOS 2.04.

It is a Novus showcase: an ordinary `std` Rust program that talks to AmigaOS
only through the SDK's `amiga-sys` crate. It is about 2,800 lines of code
(3,600 with comments and tests).

**Minimum system.** The window needs AmigaOS 3.2 (`window.class`,
`layout.gadget` and `listbrowser.gadget` version 47). `LIST` needs AmigaOS
2.04; without `diskfont.library` it lists only the fonts in memory.
`SPECIMEN` also needs `iffparse.library`. Anything missing is said in one
line and the program ends with return code 10.

## Run

```
fontbook
fontbook LIST
fontbook SPECIMEN <font> <size> <file>
fontbook --selftest
```

With no arguments the window opens on the default public screen:

- a list of every font family (`AvailFonts`: memory, disk, scaled and
  outline) with its sizes, kind and style; a click on a column title sorts;
- three tabs. **Specimen** shows the sample text at the chosen size and up
  to three more of the family's sizes, in the soft styles ticked, and the
  alphabet. **Character map** shows all 256 characters; a click on one
  enlarges it (`BitMapScale`) beside what `tf_CharLoc`, `tf_CharSpace` and
  `tf_CharKern` say about it. **Details** shows the fields of the
  `TextFont`, the entries of the `.font` file, and for an outline font the
  tags of its `.otag` file and one glyph made by the `bullet.library`
  engine at the chosen point size;
- a size chooser, number and slider, Bold/Italic/Underline, the sample text,
  a file name with a requester, **Export** and **Print list**.

The iconify gadget or menu item hides the window behind an AppIcon on the
Workbench; a double click on it brings the window back. Save Settings saves
the window's place and size in `ENV:fontbook.prefs` (and `ENVARC:`); without
that file the `LEFT`, `TOP`, `WIDTH` and `HEIGHT` tool types of the program's
icon are used. Ctrl-C quits. The shell commands switch the "Please insert
volume" requester off.

### Menus

The menus follow the Amiga User Interface Style Guide: Project, the
program's own View menu, Settings. They are new-look menus, built the C way
from one `NewMenu` array with `CreateMenusA`, and laid out with
`LayoutMenusA` and attached with `SetMenuStrip` each time the window opens.

| Menu | Item | Key | What it does | Ghosted when |
| --- | --- | --- | --- | --- |
| Project | Save As... | A | Asks for a file name (the File gadget's requester) and exports the specimen to it as an ILBM picture | no font is selected, or there is no `iffparse.library` |
| | Print | P | Writes the font list beside the export file, as `name.txt` | no font is selected |
| | About... | | Name and version in a requester | |
| | Quit Fontbook... | Q | Quits; there is nothing unsaved to ask about | |
| View | Specimen, Character Map, Details | 1 2 3 | Picks the tab; the one shown is checked | |
| | Bold, Italic, Underline | | Toggles the style; checked while it is on | |
| | Sort By > Family, Sizes, Kind, Style | | Sorts the list by that column; the column is checked | |
| | Sort By > Reversed | | Toggles the direction of the sort | |
| | Iconify | I | Hides the window behind an AppIcon | there is no `workbench.library` or `icon.library` |
| Settings | Save Settings | | Saves the window's place and size | |

The menus are kept in step with the program as it runs. After every event
the item flags are compared with what the program's state asks for: an item
that cannot be used is ghosted with `OffMenu` and brought back with `OnMenu`;
if a checkmark is wrong (the tab was changed with the clicktab, a style with
its checkbox, the sort by a click on a column title) the strip is cleared
with `ClearMenuStrip`, the flags are set (`set_checked`) and it is attached
again with `ResetMenuStrip`. The other way round, a menu item sets its gadget.
When the user picks several items in one go, every one is run, following
`NextSelect`.

Changed from the earlier menus: Export specimen (E) is Save As... (A), the
guide's letter; Snapshot window (S) is Save Settings without a key, because
S belongs to Save; Print, Iconify, Quit and 1 2 3 keep their keys.

`LIST` prints the catalogue to the shell. `SPECIMEN` draws the specimen page
off screen, 640 by 256 in the Workbench screen's depth and colours, and
writes it as an IFF ILBM picture. Export does the same from the window;
Print list writes the catalogue beside the export file, as `name.txt`.

## Build

With the Novus toolchain as the compiler and `AMIGA_NDK` set to an NDK 3.2
directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/fontbook`.

## Test

`cargo test --target aarch64-apple-darwin` runs the tests of the parts that
need no Amiga: decoding `AvailFonts`, grouping families, checking metric
tables, parsing `.otag` files and window snapshots, ByteRun1 and `BMHD`, the
command line. 10 tests pass.

`fontbook --selftest` tests the rest on the machine it runs on, a line a
step, ending in `PASS selftest` or `FAIL selftest: why`. It lists the fonts
(topaz 8 and 9 must be there, and disk fonts if there is a
`diskfont.library`), opens every family at one size and checks its metric
tables, draws each page off screen and checks that it has pixels and that
the outer two are untouched, asks the outline engine for a glyph, opens the
real window and works it as a user would (tabs, list, size, styles, text,
sorting, a click in the character map, export, the event loop ending on
Ctrl-C), reads the exported picture's `BMHD` back, and then checks that
every font has the accessor count it started with and that repeating the
whole round, menus included, does not use memory up.

The menus are tested on the real window: every command's item is found by
its menu number with `ItemAddress`; every command is run through the handler
the event loop gives a `WMHI_MENUPICK` to; an `IDCMP_MENUPICK` message put at
the window's port comes out of `WM_HANDLEINPUT` and runs its command; with
the selection taken away `ITEMENABLED` is clear on Save As... and Print, and
set again with a font selected; `CHECKED` follows the clicktab, the
checkboxes and the sort, and the gadgets follow the menu; a pick whose
`NextSelect` names a second item runs both; the strip still works after the
window is resized, and after it is closed and opened again as Iconify does.
In the test About... prints its text and Save As... takes the file name as
it stands, since nobody is there to answer a requester.

Results seen, all under emulation (FS-UAE, 68020); it has not run on real
hardware:

| System | Result |
| --- | --- |
| A1200, Kickstart 3.2, AmigaOS 3.2 disk: 97 fonts in 40 families | `PASS selftest`, 30 steps; no AppIcon, Workbench not being loaded |
| A1200, Kickstart 3.0, ROM only | `PASS selftest`, 8 steps; disk fonts, outline engine, window (with its menus) and export skipped, each with its reason |
| A3000, Kickstart 2.04, ROM only | `PASS selftest`, 8 steps; the same steps skipped |

On both ROM-only systems `LIST` prints topaz, `SPECIMEN` says it needs
`iffparse.library`, and no arguments says the window needs AmigaOS 3.2.
On the 3.2 system `LIST` prints the 40 families, `SPECIMEN CGTimes 36` and
`SPECIMEN helvetica.font 30` (an outline and a scaled bitmap font) each
write a picture, an unknown font is refused by name, and a file on a volume
that is not there is an error, not a requester.

The self-test found a defective font on the test disk: `broadway/16` says
it has characters 32 to 127 but its `tf_CharLoc` table ends one entry
short, inside the file's relocation table. The test reports such disk fonts
and does not fail for them. Whether it shows depends on what lies
after the font in memory: it was reported in the runs with Workbench loaded
and not in the others.

## What it shows of the SDK

| Library | Safe methods | `unsafe` vectors |
| --- | --- | --- |
| exec | `Wait`, `SetSignal`, `FindTask`, `Forbid`, `CreateMsgPort`, `GetMsg`, `AllocMem`, `AvailMem` | `AddTail`, `RemHead`, `ReplyMsg`, `Signal`, `PutMsg` (self-test) |
| dos | `Open`, `Close`, `Write`, `Output`, `Lock`, `GetVar`, `SetVar`, `DeleteVar`, `Delay` (self-test) | |
| graphics | `InitBitMap`, `InitRastPort`, `OpenFont`, `SetFont`, `SetAPen`, `SetBPen`, `SetDrMd`, `SetRast`, `Move`, `Text`, `TextExtent`, `FontExtent`, `AskSoftStyle`, `SetSoftStyle`, `RectFill`, `ReadPixel`, `BltBitMap`, `BltBitMapRastPort`, `ScalerDiv`, `GetBitMapAttr`, `GetRGB4`, `WaitBlit` | `BitMapScale` |
| intuition | `LockPubScreen`, `GetScreenDrawInfo`, `DisplayBeep`, `SetMenuStrip`, `ClearMenuStrip`, `ResetMenuStrip`, `OnMenu`, `OffMenu`, `ItemAddress`, `EasyRequestArgs`, `SizeWindow` (self-test) | `NewObjectA`, `DisposeObject`, `SetAttrsA`, `GetAttr`, `SetGadgetAttrsA`, `RefreshGList` (raw vector, for one BOOPSI gadget), `DoGadgetMethodA` |
| gadtools | `GetVisualInfoA`, `CreateMenusA`, `LayoutMenusA` | |
| utility | | `CallHookPkt` (sends a method to an object) |
| diskfont | `AvailFonts`, `OpenDiskFont`, `NewFontContents` | `OpenDiskFont` (for a scaled or outline size) |
| bullet | `OpenEngine` | `SetInfoA`, `ObtainInfoA`, `ReleaseInfoA` |
| iffparse | `AllocIFF`, `InitIFFasDOS`, `OpenIFF`, `PushChunk`, `WriteChunkBytes`, `PopChunk`, `CloseIFF`, `PropChunk`, `StopChunk`, `ParseIFF`, `FindProp` | |
| icon | `GetDiskObject`, `GetDefDiskObject`, `FindToolType` | |
| workbench | | `AddAppIconA`, `RemoveAppIcon` |
| listbrowser | `LISTBROWSER_GetClass`, `AllocListBrowserNodeA` | `SetListBrowserNodeAttrsA`, `GetListBrowserNodeAttrsA`, `FreeListBrowserNode`, `AllocLBColumnInfoA`, `FreeLBColumnInfo` |
| chooser, clicktab | `CHOOSER_GetClass`, `AllocChooserNodeA`, `CLICKTAB_GetClass`, `AllocClickTabNodeA` | `FreeChooserNode`, `FreeClickTabNode` |
| window, layout, button, string, integer, slider, checkbox, label, bevel, space, getfile | each one's `_GetClass` | |

87 vectors are called through safe methods and 27 through `unsafe` ones.
Closing, unlocking and freeing is done by the SDK's guards, `FreeMenus` and
`FreeVisualInfo` among them. All 40 `unsafe` blocks are in two modules, each
behind a safe interface, and each says why it is sound: 22 in `sys.rs` and
18 in `boopsi.rs`. The other six modules have none.

The menus need no `unsafe` of their own: every menu call above is a safe
method. In `amiga-sys` the window guard owns the menus that are its strip:
`SetMenuStrip` moves them in, `ClearMenuStrip` gives them back, and a guard
that is dropped clears the strip first. So the program is one struct,
`gui::App`, with the window object, the gadgets and the state, and plain
`&mut self` methods open the window, flip a checkmark and handle an event.
window.class opens the window, so `boopsi::WindowObject` makes the guard with
`Window::borrow_raw` (one `unsafe` block), which never closes the window; it
is dropped, clearing the strip, before `WM_CLOSE` is sent. window.class is
given no `WINDOW_MenuStrip` or `WINDOW_NewMenu`: the strip is the program's,
and `WM_HANDLEINPUT` reports its picks all the same. The same guard gives the
window's borders, inner size and mouse position, and its RastPort for
`BltBitMapRastPort` and `ReadPixel`, through safe accessors. The gadgets are
BOOPSI objects, foreign to GadTools, so one of them is refreshed with the raw
`RefreshGList` function. Four of the blocks in `sys.rs` are for the self-test
only: one writes `NextSelect` to chain two picks and three send the window
an `IDCMP_MENUPICK` message, since only a user can do either.

## Layout

| File | Contents |
| --- | --- |
| `src/fonts.rs` | Font lists, families, metric tables, `.otag` files, the catalogue, window snapshots: plain data, tested on the development machine |
| `src/ilbm.rs` | `BMHD`, ByteRun1 and planar pictures; writing and reading the file with iffparse |
| `src/sys.rs` | The libraries, and the operations `amiga-sys` leaves `unsafe`: font tables, bitmap planes, scaling, the outline engine, the AppIcon, the self-test's menu picks |
| `src/boopsi.rs` | A safe toolkit over the ReAction classes: objects, label lists, attributes, methods, the window object and its open window |
| `src/render.rs` | The three pages, drawn off screen; export and catalogue |
| `src/gui.rs` | `App`: the window, the gadgets and the menus, what they do, the event loop, settings and iconify |
| `src/selftest.rs` | `--selftest` |

## Limits

- Neither the window nor the menus have been looked at by a person: the
  self-test checks that the gadgets and menu items work and that pages are
  drawn, not how they look. No menu was pulled down with the mouse and no
  shortcut key pressed; the pick the test sends is a message it makes itself.
- There is no Edit menu: Copy would need the clipboard, and `amiga-sys` has
  `OpenClipboard` and `InitIFFasClip` only as `unsafe` vectors.
- Quit Fontbook... has the guide's dots but asks nothing: there is never
  anything unsaved. Print writes a text file; nothing goes to a printer.
- A click on a column title sorts twice, by the gadget and then by the
  program, which keeps the direction it shows in the menu.
- A page is drawn off screen and copied into the window, because the
  render hook of `space.gadget` needs a callback with arguments in
  registers.
- The character map draws each character with `Text`, so characters the
  font lacks show its default glyph.
- Sizes go from 4 to 200. A bitmap font is opened only at a size it has
  unless a size is typed or the slider moved; then diskfont scales it.
- The outline engine is asked for one glyph at 72 dots an inch; kerning
  pairs and the width list are not shown.
- Sorting is the gadget's own, by text: the Sizes column sorts as text.
- The file requester and the About requester are not covered by the
  self-test, nor is a double click on the AppIcon.
- Without Workbench running, Iconify beeps and says why in the shell.

## Menus on screen

![Each menu pulled down under FS-UAE on AmigaOS 3.2](menus.png)
