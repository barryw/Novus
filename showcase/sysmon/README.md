# sysmon

A system monitor for AmigaOS, written in Rust with the Novus toolchain. It is
an ordinary `std` binary that talks to the system only through `amiga-sys`.

It opens a GadTools window on the default public (Workbench) screen. A cycle
gadget chooses one of nine pages; a listview shows the rows:

| Page | Shows |
| --- | --- |
| Tasks | name, type, priority, state, stack size and free, signal masks; sorted; read under `Forbid` |
| Memory | every `MemHeader`: bounds, size, free, largest block; chip and fast totals; a scrolling graph of free memory |
| Libraries, Devices | name, version.revision, open count, priority, base |
| Resources | name, priority, base |
| Ports, Semaphores | name, priority, signal action and task; nest count, waiters and owner |
| Volumes and assigns | the DOS list; size, used and free from `Info` for each mounted volume |
| Hardware | CPU and FPU from `AttnFlags`, chip set, clock rates, uptime, system and battery clock time, expansion boards, display modes |

`timer.device` wakes the program in the same `Wait` as the window. Ctrl-C
quits.

## Menus

Laid out after the Amiga User Interface Style Guide, built the C way from a
`NewMenu` array (`CreateMenusA`, `LayoutMenusA`, `SetMenuStrip`), new-look
on V39 and later. Shortcuts are Right-Amiga and the letter.

| Menu | Item | Key | What it does | Ghosted |
| --- | --- | --- | --- | --- |
| Project | Save | S | writes every page as text to the file last saved to; `RAM:sysmon.txt` until Save As chose another | never |
| | Save As... | A | asks for a file with the ASL requester, writes the report there and remembers the name | without `asl.library` V38 |
| | About... | ? | requester with the name, the version (0.1.0) and what it is | never |
| | Quit Sysmon... | Q | quits; there is nothing unsaved to ask about | never |
| View | Tasks ... Hardware | | nine items, one checked: shows that page; the cycle gadget follows, and choosing a page with the gadget moves the checkmark | never |
| | Update Now | U | reads the page and samples memory at once, as the Update button | never |
| | Clear Graph | | forgets the memory history and starts the graph again | on every page but Memory |
| Settings | Update Rate > Every Second, Every 2 Seconds, Every 5 Seconds, Paused | 1 2 5 0 | four sub-items, one checked: the time between updates | never |

The menus change while the program runs. Items are ghosted and brought back
in the attached strip with `OffMenu` and `OnMenu` as the page changes. A
checkmark the user did not move himself (the cycle gadget chose the page)
is moved the way Intuition asks: `ClearMenuStrip`, the `CHECKED` flags
through `MenuItemMut::set_checked`, `ResetMenuStrip`. The strip itself is read
after every event (`ItemAddress`, `MenuItem::flags`) and only touched where
it differs from the program's state. An `IDCMP_MENUPICK` is followed along
its `NextSelect` chain, so every item picked in one go is done; the item's
command is the number GadTools keeps with it (`nm_UserData`).

Left out, and why: **Edit** has no item, since Copy would need the clipboard
and `amiga-sys` has only `unsafe` methods for `OpenClipboard`,
`InitIFFasClip` and `CloseClipboard`. **Print** is not offered because it
could not be seen to print on the test systems. Settings has no Save
Settings: nothing is kept between runs. Where the Style Guide is silent:
the name and place of the program's own menu (View, between Project and
Settings), mutually exclusive items in a sub-menu, and shortcuts other than
its ten letters. Its table gives Quit an ellipsis; sysmon follows it, though
Quit never asks.

## The window's layout

Every rectangle in the window, gadget or drawing, comes from one
`amiga-layout` tree (`src/layout.rs`):

```
column, pad 4, gap 3
  row, gap 3:  Cycle | spacer | Update
  column, gap 2, grows in steps of one row (at most 8 rows beside the graph)
    row:       space 4 | Header (grows) | space 4 + 16     titles over the list's text
    List (grows)
  column named Graph, pad 3, gap 1, grows                  only on the Memory page
    row, gap 2 characters:  ChipLegend | FastLegend | spacer
    Plot (grows)
  Status
```

The list is given whole rows only (`step`), so GadTools has nothing to trim
and the status line follows it directly; beside the graph it stops at eight
rows (`at_most`) and the graph takes the rest. The graph's bevel box is the
rectangle of its named column. The self-test and the host tests take each
part's smallest size back from the tree (`Node::leaves`).

The leaves' smallest sizes are measured when the window opens: the two
gadgets from `TextLength` of their labels in the screen's font plus the
gadget kind's frame, everything else from `TextLength` in the fixed-width
font of the rows: the widest line of all nine pages as the system is then,
a status line with every number at its largest, the graph's legends. The
tree's `min()` plus the border is the window's minimum size
(`WindowLimits`), and the window opens that wide and six rows taller.

On a screen too narrow for that (the Tasks page is 89 characters wide: 890
pixels in the 10 pixel wide topaz 9 of the test systems, on a 640 pixel
screen) the window opens as wide as the screen, and its minimum comes from
the widest first column and the first status field instead. Titles and
numbers are still never cut: the titles and rows show the columns that fit
(a column counts when its title, or all of it if it is right-aligned, fits),
and the status line the fields that fit. Only the text of the last column
shown may run into the list's edge.

On `IDCMP_NEWSIZE` the tree is placed in the new inner area: the gadgets
are removed and freed, the area cleared, new gadgets made in the new
rectangles (`RemoveGList`, `FreeGadgets`, `EraseRect`, `CreateContext`,
`CreateGadgetA`, `AddGList`, `RefreshGList`, `GT_RefreshWindow`), the cycle
gadget on its page and the list with its rows at the row it showed. The
menu strip stays attached meanwhile. Intuition also sends the event for a
size it refused; nothing is rebuilt then.

## How the safe GadTools API shapes the program

`amiga-sys` gives GadTools and Intuition's gadget and menu vectors as safe
methods. The `Window` owns what is attached to it: `AddGList` moves the
`GadgetList` in and `RemoveGList` gives it back, `SetMenuStrip` moves the
`Menus` in and `ClearMenuStrip` gives them back. Only the screen and its
`VisualInfo` must outlive the window, so `app::run` gets those two first and
everything else is one value: `App` owns the `Stage` (window, fonts, timer),
and `App::handle` is the whole of an event: it acts, makes the gadgets again
where the size or the page asks for it (`Stage::dress`) and brings the menus
in step (`Stage::sync_menus`). A gadget is found by its id when it is needed
(`window.gadgets()?.gadget(id)`); no handle is kept. The window's RastPort
is `Window::rport`, a guard made for each piece of drawing; the fixed-width
font is set into it for text and the window has its own font back when the
guard goes. The self-test drives the same `App` through plain functions.

**Minimum system:** AmigaOS 2.04 (V37), 68020. With `locale.library` (V38,
on disk) numbers are grouped as the locale says; without it they are plain.
Save As needs `asl.library` V38 and is ghosted without it; Save writes
`RAM:sysmon.txt` then. Under V37 the listview goes back to the top on each update
and each resize (keeping its place needs `GT_GetGadgetAttrsA`, V39), and the menus have the old look. If a library that is
needed does not open, sysmon says which and exits with code 20.

## Run

```
sysmon                  ; the window
sysmon --report FILE    ; every page as text in FILE, no window
sysmon --selftest       ; opens the window, drives it, prints PASS or FAIL
```

## Build

From the Novus tree, with the toolchain's `cargo` wrapper for
`m68020-unknown-amigaos`: `cargo build --release` in this directory.

## Test

Pure logic (formatting, tables, sorting, layout, the menu table, graph
history) has host tests: `cargo test --target aarch64-apple-darwin`. 19
tests pass; four of them place the layout tree (minimum size, every part
inside the area and apart from the minimum up, where spare room goes, titles
over the list's text), two cut tables and the status line to a width, and
two check the menus (where Intuition counts each item, the number kept with
it, which items exclude which, what a state checks and ghosts).

`--selftest` runs on the target. It opens the real window, shows every page
and checks what must be on it (its own task running, `exec.library`,
`dos.library`, `graphics.library`, `timer.device`, `RAM:`, the CPU, titles
and status line within their width), places the layout in the smallest
inner area and checks every part (inside, apart, at least its measured
size), forces updates and reads the graph's pixels back, waits for two real
timer ticks, scrolls the list and sizes the window six times with
`SizeWindow` (smallest, opening size, between; with and without the graph),
checking after each that the gadgets' boxes are the layout's, the cycle
gadget shows its page, and the list has its rows and its place; asks for a
size below the minimum and sees the window keep its size, saves the report
to `RAM:` and reads it back, sends itself Ctrl-C, closes everything, then
does it all three times more and compares free memory after each.

The menus in it. The strip is read through `ItemAddress` with
`FULLMENUNUM` of each item's place: all 23 items and bars are found and
carry their own number, four numbers the strip does not have find nothing,
the page and the rate in use are the only items with `CHECKED`, and
`ITEMENABLED` is clear exactly on the items that cannot be used. That check
runs 34 times in a run: when the window opens, after each of the nine pages
chosen through the cycle gadget's handler (the checkmark follows; Clear
Graph is enabled on Memory and ghosted again after it), after each of the
seven resizes, and after each pick. Picks go through the handler of a real
`IDCMP_MENUPICK`: the items are linked by `NextSelect` as Intuition links
them and the first number is followed. Picked so: each page (the cycle
gadget is then asked, V39), each rate, rate 5 and Memory in one go (both
done), Update Now, Clear Graph on Memory (one sample left) and on Tasks
(ghosted; nothing happens), three items in one go, Save (the file is read
and deleted), Save As where it is ghosted (nothing happens), Quit (quits).
A pick staged this way does not move the checkmark as Intuition would for a
user, so each page or rate picked also takes the program through
`ClearMenuStrip`, `set_checked`, `ResetMenuStrip`. About, and Save As where
`asl.library` is there, open requesters that wait for a user and are not
picked.

Results seen in FS-UAE (emulated; not run on real hardware):

| System | `--selftest` | `--report` | Notes |
| --- | --- | --- | --- |
| A1200 68020, Kickstart 3.2 (47.x) with disk libraries | PASS, rc 0, 34 lines | rc 0, 8361 bytes | locale grouping; ASL requester allocates, Save As enabled; new-look menus asked for |
| A1200 68020, Kickstart 3.0 (39.x), ROM only | PASS, rc 0, 34 lines | rc 0, 8286 bytes | no locale, no asl: plain numbers, Save As ghosted |
| A3000 68030/68882, Kickstart 2.04 (37.x), ROM only | PASS, rc 0, 34 lines | rc 0, 8136 bytes | as 3.0; `AttnFlags` decoded as 68030 with 68882; cycle page and list row not readable (V37), so not checked after a resize or a pick |

On all three (640 by 256 screen, topaz 9): the window opened 640 by 202, its
minimum was 372 by 148, and the narrow-screen rule applied (Tasks showed 5
or 6 of its 9 columns in 60 characters). The six resizes went 372 by 148,
640 by 202, 509 by 179 and back; the button followed the right edge (x 280,
548, 417), and the list view's box was exactly the layout's rectangle each
time (356 by 76, 624 by 130, 493 by 103: 8, 14 and 11 whole rows); under
V39 and later the list stayed at row 5 of 62 through every resize. Sizing
the smallest window by (-8, -8) left it 372 by 148; Intuition sent a size
event all the same. Free memory was identical after each of the four runs
on every system; each run makes and frees the menus once, makes the gadgets
anew more than a dozen times (seven resizes, every change to or from the
Memory page) and detaches and attaches the strip more than twenty times.

The `--selftest` column is from the build with the window owning its gadgets
and menus; `--report` was run again on 3.2 only, the other two figures are
from the build before it (that path did not change).

Seen on 3.2 with the earlier build: an unknown argument prints the usage and returns 20;
`--report SYS:nodir/x` prints `cannot write SYS:nodir/x: AmigaDOS error 205`
and returns 20.

Not tested: the window under a real user (mouse, the modal About and ASL
requesters, menu picks and shortcuts through Intuition, the checkmarks
Intuition moves itself), non-topaz or proportional screen fonts, screens
other than 640 by 256, real hardware. Nobody has looked at the window or
its menus: the self-test reads boxes, attributes, menu item flags and the
graph's pixels, not the picture. A screen wide enough for every
page's text, where the minimum is the whole text, has only been placed by
the host tests.

## Files

| File | Lines | What |
| --- | --- | --- |
| `src/main.rs` | 88 | arguments, exit codes |
| `src/fmt.rs` | 314 | numbers, sizes, times, ISO 8859-1, aligned tables cut to the columns that fit; tests |
| `src/model.rs` | 739 | what each page holds and how it becomes a table; the status line's fields; the report; tests |
| `src/layout.rs` | 467 | the `amiga-layout` tree, its measured sizes and the check of a placement; the menu table, where each item is, what a state checks and ghosts; tests |
| `src/graph.rs` | 95 | graph history and scaling; tests |
| `src/sys.rs` | 733 | **unsafe**: reads Exec lists, the DOS list, hardware; clocks and dates |
| `src/ui.rs` | 833 | **unsafe**: measuring, the window, gadgets and their re-creation, menus, timer request, drawing, requesters |
| `src/app.rs` | 410 | which page, when to update, the graph, saving, what the menus must show; the event loop |
| `src/selftest.rs` | 388 | `--selftest` |

4,067 lines in all (3,180 without blank and comment lines; 369 are tests).
All `unsafe` is in `sys.rs` (27 blocks, 5 `unsafe fn`) and `ui.rs` (8
blocks, down from 28); the other seven files have none. `amiga-layout` is
the one crate used besides `amiga-sys`; it makes no system call.

No GadTools vector and no gadget-list or menu vector of Intuition is called
through `unsafe` any more, and no field of a `Window`, `Screen`, `Gadget`,
`Menu` or `IntuiMessage` is read through a raw pointer. The eight blocks left
in `ui.rs`:

| Blocks | What | Why `amiga-sys` needs it |
| --- | --- | --- |
| 5 | `timer.device` request: `CreateIORequest`, `OpenDevice`, `SendIO`, `AbortIO`/`WaitIO`, `CloseDevice`/`DeleteIORequest` | no safe device I/O |
| 1 | `GfxBase->DefaultFont` read under `Forbid` | no accessor for the system default font |
| 1 | `AslRequest` and reading the `FileRequester` | `unsafe` in `amiga-sys` |
| 1 | writing `NextSelect` of menu items, for the self-test's chained pick | only Intuition sets it; nothing safe writes it |

## Libraries and vectors

81 vectors are called through safe `amiga-sys` methods, 12 through `unsafe`
(before the move to the safe GadTools API: 56 and 35).

| Library | Safe | Unsafe |
| --- | --- | --- |
| exec | `AvailMem` `CreateMsgPort` `FindTask` `Forbid` `GetMsg` `SetSignal` `Wait` | `Disable` `CreateIORequest` `DeleteIORequest` `OpenDevice` `CloseDevice` `SendIO` `AbortIO` `WaitIO`; reading `ExecBase` and its lists |
| dos | `Open` `Read` `Write` `Close` `DeleteFile` `Lock` `Info` `NameFromLock` `AddPart` `FilePart` `GetProgramName` `DateStamp` `DateToStr` | `LockDosList` `NextDosEntry` `UnLockDosList`; `pr_WindowPtr` |
| graphics | `OpenFont` `FontExtent` `InitBitMap` `InitRastPort` `SetFont` `TextLength` `Text` `Move` `Draw` `RectFill` `EraseRect` `ScrollRaster` `SetAPen` `SetBPen` `SetDrMd` `ReadPixel` `NextDisplayInfo` `ModeNotAvailable` `GetDisplayInfoData` | reading `GfxBase` |
| intuition | `LockPubScreen` `GetScreenDrawInfo` `OpenWindowTagList` `WindowLimits` `SizeWindow` `RefreshWindowFrame` `EasyRequestArgs` `DisplayBeep` `AddGList` `RemoveGList` `RefreshGList` `SetMenuStrip` `ClearMenuStrip` `ResetMenuStrip` `OnMenu` `OffMenu` `ItemAddress`; accessors `Window::border_*`, `inner_width`, `inner_height`, `Screen::font`, `Window::rport`, `gadgets`, `menu_strip` | none |
| gadtools | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_SetGadgetAttrsA` `GT_GetGadgetAttrsA` (V39) `CreateMenusA` `LayoutMenusA` `FreeMenus` `GT_GetIMsg` `GT_ReplyIMsg` `GT_RefreshWindow` `GT_BeginRefresh` `GT_EndRefresh` `DrawBevelBoxA` | none (one field write, `NextSelect`, for the self-test) |
| timer | `ReadEClock` `GetSysTime` `SubTime` `CmpTime` | (the request itself is exec I/O) |
| utility | `Amiga2Date` | |
| locale | `OpenLocale` | reading the `Locale` structure |
| expansion | `FindConfigDev` | |
| battclock | `ReadBattClock` | |
| asl | `AllocAslRequest` | `AslRequest`; reading the `FileRequester` |

`FreeGadgets`, `FreeVisualInfo` and `GT_EndRefresh` happen when their guard
is dropped; the last `RemoveGList` and `ClearMenuStrip`, and `FreeMenus`,
when the window is.

layers.library is not called: the window is smart refresh and Intuition does
the clipping.

## Limits

- At most 256 tasks, nodes or DOS entries a page, names cut at 47 bytes:
  nothing is allocated while task switching is forbidden.
- The running task's free stack is measured from a local variable, not `tc_SPReg`.
- Resources show no version or open count: a resource base need not be a `struct Library`.
- Grouping comes from the locale's separator and group sizes;
  `FormatString` and `FormatDate` need a register-argument hook, which Rust
  without assembly cannot write.
- Volume sizes are asked only of volumes whose handler is running, with
  system requesters off, so an absent disk shows "not available".
- The chip set is `ChipRevBits0` as found. The emulated A1200 reported ECS on
  every boot; none of them ran `SetPatch`, which may be why (not verified).
- The listview uses the system default fixed font; the gadgets use the screen font.

## Menus on screen

![Each menu pulled down under FS-UAE on AmigaOS 3.2](menus.png)
