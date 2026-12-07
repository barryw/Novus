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

Menus: Project (Save snapshot as text... `S`, About... `?`, Quit `Q`) and
Settings (Update rate: 1s `1`, 2s `2`, 5s `5`, Paused `0`). `timer.device`
wakes the program in the same `Wait` as the window. Ctrl-C quits.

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
rectangles (`RemoveGList`, `EraseRect`, `FreeGadgets`, `CreateGadgetA`,
`AddGList`, `RefreshGList`, `GT_RefreshWindow`), the cycle gadget on its
page and the list with its rows at the row it showed. Intuition also sends
the event for a size it refused; nothing is rebuilt then.

**Minimum system:** AmigaOS 2.04 (V37), 68020. With `locale.library` (V38,
on disk) numbers are grouped as the locale says; without it they are plain.
With `asl.library` V38 Save asks for a name; without it Save writes
`RAM:sysmon.txt`. Under V37 the listview goes back to the top on each update
and each resize (keeping its place needs `GT_GetGadgetAttrsA`, V39). If a library that is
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

Pure logic (formatting, tables, sorting, layout, menu numbers, graph history)
has host tests: `cargo test --target aarch64-apple-darwin`. 18 tests pass;
four of them place the layout tree (minimum size, every part inside the
area and apart from the minimum up, where spare room goes, titles over the
list's text) and two cut tables and the status line to a width.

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
size below the minimum and sees the window keep its size, chooses each
update rate by menu number, saves the report to `RAM:` and reads it back,
sends itself Ctrl-C, closes everything, then does it all again and compares
free memory.

Results seen in FS-UAE (emulated; not run on real hardware):

| System | `--selftest` | `--report` | Notes |
| --- | --- | --- | --- |
| A1200 68020, Kickstart 3.2 (47.x) with disk libraries | PASS, rc 0, 28 lines | rc 0, 8554 bytes | locale grouping; ASL requester allocates; free memory identical after runs 1 and 2 |
| A1200 68020, Kickstart 3.0 (39.x), ROM only | PASS, rc 0, 28 lines | rc 0, 8286 bytes | no locale, no asl: plain numbers, fixed save name |
| A3000 68030/68882, Kickstart 2.04 (37.x), ROM only | PASS, rc 0, 28 lines | rc 0, 8136 bytes | as 3.0; `AttnFlags` 0077 decoded as 68030 with 68882; cycle page and list row not readable (V37), so not checked after a resize |

On all three (640 by 256 screen, topaz 9): the window opened 640 by 202, its
minimum was 372 by 148, and the narrow-screen rule applied (Tasks showed 5
or 6 of its 9 columns in 60 characters). The six resizes went 372 by 148,
640 by 202, 509 by 179 and back; the button followed the right edge (x 280,
548, 417), and the list view's box was exactly the layout's rectangle each
time (356 by 76, 624 by 130, 493 by 103: 8, 14 and 11 whole rows); under
V39 and later the list stayed at row 5 of 62 through every resize. Sizing
the smallest window by (-8, -8) left it 372 by 148; Intuition sent a size
event all the same. Free memory was identical after the first and second run,
each with seven resizes.

Also seen on 3.2: an unknown argument prints the usage and returns 20;
`--report SYS:nodir/x` prints `cannot write SYS:nodir/x: AmigaDOS error 205`
and returns 20.

Not tested: the window under a real user (mouse, the modal About and ASL
requesters, menu picks through Intuition), non-topaz or proportional screen
fonts, screens other than 640 by 256, real hardware. Nobody has looked at
the window since the layout changed: the self-test reads boxes, attributes
and the graph's pixels, not the picture. A screen wide enough for every
page's text, where the minimum is the whole text, has only been placed by
the host tests.

## Files

| File | Lines | What |
| --- | --- | --- |
| `src/main.rs` | 90 | arguments, exit codes |
| `src/fmt.rs` | 314 | numbers, sizes, times, ISO 8859-1, aligned tables cut to the columns that fit; tests |
| `src/model.rs` | 739 | what each page holds and how it becomes a table; the status line's fields; the report; tests |
| `src/layout.rs` | 352 | the `amiga-layout` tree, its measured sizes and the check of a placement; menus and menu numbers; tests |
| `src/graph.rs` | 91 | graph history and scaling; tests |
| `src/sys.rs` | 733 | **unsafe**: reads Exec lists, the DOS list, hardware; clocks and dates |
| `src/ui.rs` | 1003 | **unsafe**: measuring, the window, gadgets and their re-creation, menus, timer request, drawing, requesters |
| `src/app.rs` | 353 | which page, when to update, the graph, saving |
| `src/selftest.rs` | 266 | `--selftest` |

3,941 lines in all (3,121 without blank and comment lines; 342 are tests).
All `unsafe` is in `sys.rs` (27 blocks, 5 `unsafe fn`) and `ui.rs` (28
blocks); the other seven files have none. `amiga-layout` is the one crate
used besides `amiga-sys`; it makes no system call.

## Libraries and vectors

56 vectors are called through safe `amiga-sys` methods, 35 through `unsafe`.

| Library | Safe | Unsafe |
| --- | --- | --- |
| exec | `AvailMem` `CreateMsgPort` `FindTask` `Forbid` `GetMsg` `SetSignal` `Wait` | `Disable` `CreateIORequest` `DeleteIORequest` `OpenDevice` `CloseDevice` `SendIO` `AbortIO` `WaitIO`; reading `ExecBase` and its lists |
| dos | `Open` `Read` `Write` `Close` `DeleteFile` `Lock` `Info` `NameFromLock` `AddPart` `FilePart` `GetProgramName` `DateStamp` `DateToStr` | `LockDosList` `NextDosEntry` `UnLockDosList`; `pr_WindowPtr` |
| graphics | `OpenFont` `FontExtent` `InitBitMap` `InitRastPort` `SetFont` `TextLength` `Text` `Move` `Draw` `RectFill` `EraseRect` `ScrollRaster` `SetAPen` `SetBPen` `SetDrMd` `ReadPixel` `NextDisplayInfo` `ModeNotAvailable` `GetDisplayInfoData` | raw `SetFont` on the window's RastPort; reading `GfxBase` |
| intuition | `LockPubScreen` `GetScreenDrawInfo` `OpenWindowTagList` `WindowLimits` `SizeWindow` `RefreshWindowFrame` `EasyRequestArgs` `DisplayBeep` | `SetMenuStrip` `ClearMenuStrip` `ItemAddress` `AddGList` `RemoveGList` `RefreshGList` |
| gadtools | none | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_SetGadgetAttrsA` `GT_GetGadgetAttrsA` (V39) `CreateMenusA` `LayoutMenusA` `FreeMenus` `GT_GetIMsg` `GT_ReplyIMsg` `GT_RefreshWindow` `GT_BeginRefresh` `GT_EndRefresh` `DrawBevelBoxA` |
| timer | `ReadEClock` `GetSysTime` `SubTime` `CmpTime` | (the request itself is exec I/O) |
| utility | `Amiga2Date` | |
| locale | `OpenLocale` | reading the `Locale` structure |
| expansion | `FindConfigDev` | |
| battclock | `ReadBattClock` | |
| asl | `AllocAslRequest` | `AslRequest`; reading the `FileRequester` |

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
