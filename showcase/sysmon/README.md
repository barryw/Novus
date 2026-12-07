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
Settings (Update rate: 1s `1`, 2s `2`, 5s `5`, Paused `0`). The window is
resizable; the gadgets are laid out again for each size and for the screen's
font. `timer.device` wakes the program in the same `Wait` as the window.
Ctrl-C quits.

**Minimum system:** AmigaOS 2.04 (V37), 68020. With `locale.library` (V38,
on disk) numbers are grouped as the locale says; without it they are plain.
With `asl.library` V38 Save asks for a name; without it Save writes
`RAM:sysmon.txt`. Under V37 the listview goes back to the top on each update
(keeping its place needs `GT_GetGadgetAttrsA`, V39). If a library that is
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
has host tests: `cargo test --target aarch64-apple-darwin`. 12 tests pass.

`--selftest` runs on the target. It opens the real window, shows every page
and checks what must be on it (its own task running, `exec.library`,
`dos.library`, `graphics.library`, `timer.device`, `RAM:`, the CPU), forces
updates and reads the graph's pixels back, waits for two real timer ticks,
resizes the window and checks the new layout, chooses each update rate by
menu number, saves the report to `RAM:` and reads it back, sends itself
Ctrl-C, closes everything, then does it all again and compares free memory.

Results seen in FS-UAE (emulated; not run on real hardware):

| System | `--selftest` | `--report` | Notes |
| --- | --- | --- | --- |
| A1200 68020, Kickstart 3.2 (47.x) with disk libraries | PASS, rc 0 | rc 0, 8554 bytes | locale grouping; ASL requester allocates; free memory identical after runs 1 and 2 |
| A1200 68020, Kickstart 3.0 (39.x), ROM only | PASS, rc 0 | rc 0, 8286 bytes | no locale, no asl: plain numbers, fixed save name |
| A3000 68030/68882, Kickstart 2.04 (37.x), ROM only | PASS, rc 0 | rc 0, 8136 bytes | as 3.0; `AttnFlags` 0077 decoded as 68030 with 68882 |

Also seen on 3.2: an unknown argument prints the usage and returns 20;
`--report SYS:nodir/x` prints `cannot write SYS:nodir/x: AmigaDOS error 205`
and returns 20.

Not tested: the window under a real user (mouse, the modal About and ASL
requesters, menu picks through Intuition), non-topaz or proportional screen
fonts, screens other than 640 by 256, real hardware.

## Layout

| File | Lines | What |
| --- | --- | --- |
| `src/main.rs` | 90 | arguments, exit codes |
| `src/fmt.rs` | 234 | numbers, sizes, times, ISO 8859-1, aligned tables; tests |
| `src/model.rs` | 706 | what each page holds and how it becomes a table; the report; tests |
| `src/layout.rs` | 276 | rectangles for a window size and font; menus and menu numbers; tests |
| `src/graph.rs` | 91 | graph history and scaling; tests |
| `src/sys.rs` | 733 | **unsafe**: reads Exec lists, the DOS list, hardware; clocks and dates |
| `src/ui.rs` | 878 | **unsafe**: the window, gadgets, menus, timer request, drawing, requesters |
| `src/app.rs` | 367 | which page, when to update, the graph, saving |
| `src/selftest.rs` | 155 | `--selftest` |

3,530 lines in all (2,837 without blank and comment lines; 248 are tests).
All `unsafe` is in `sys.rs` (27 blocks, 5 `unsafe fn`) and `ui.rs` (25
blocks); the other seven files have none.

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
