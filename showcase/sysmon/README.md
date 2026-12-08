# sysmon

A system monitor for AmigaOS 2.04 and later on a 68020 or better: tasks,
memory, libraries, devices, resources, ports, semaphores, volumes and
hardware, one page at a time in a GadTools window on the Workbench screen.
For Amiga users who want to see what their system is doing, and for
programmers as a GadTools program written in Rust on `amiga-sys`.

![sysmon's window on the Workbench screen, showing the Tasks page](screenshot.png)
The Tasks page on AmigaOS 3.2, emulated A1200 (FS-UAE).

## Features

- Nine pages, chosen with the cycle gadget or the View menu:

  | Page | Shows |
  | --- | --- |
  | Tasks | name, type, priority, state, stack size and free, signal masks; read under `Forbid` |
  | Memory | every memory region: bounds, size, free, largest block; chip and fast totals; a scrolling graph of free memory |
  | Libraries, Devices | name, version.revision, open count, priority, base |
  | Resources | name, priority, base |
  | Ports, Semaphores | name, priority, signal action and task; nest count, waiters, owner |
  | Volumes and assigns | the DOS list; size, used and free of each mounted volume; where each assign points |
  | Hardware | CPU and FPU, chip set, clock rates, uptime, system and battery clock, number format, expansion boards, display modes |

- Updates every 1, 2 (the default) or 5 seconds, or paused; the Update
  button and View > Update Now read the page at once.
- A status line: uptime, free chip and fast memory, and the change since
  the last update.
- Save writes every page as text; Save As asks for the file with the ASL
  file requester.
- The window can be sized. Rows and titles show the columns that fit, and
  only the last column shown may be cut at the list's edge; on a screen too
  narrow for a whole page the window opens as wide as the screen.
- Numbers are grouped as the user's locale says when `locale.library` is
  there.

## Using it

sysmon has no icon; start it from the Shell:

```
sysmon                  ; opens the window
sysmon --report FILE    ; writes every page as text to FILE, opens no window
sysmon --selftest       ; opens the window, drives it, prints PASS or FAIL
```

The close gadget, Project > Quit Sysmon... or Ctrl-C in the Shell end it.
An unknown argument prints the usage and returns 20; a library that does
not open is named, and returns 20 too. Shortcuts are Right-Amiga and the
letter.

| Menu | Item | Key | What it does | Ghosted |
| --- | --- | --- | --- | --- |
| Project | Save | S | writes every page as text to the file last saved to; `RAM:sysmon.txt` until Save As chose another | never |
| | Save As... | A | asks for a file with the ASL requester, writes the report there and remembers the name | without `asl.library` V38 |
| | About... | ? | a requester with the name, the version and what it is | never |
| | Quit Sysmon... | Q | quits; there is nothing unsaved to ask about | never |
| View | Tasks ... Hardware | | nine items, one checked: shows that page; the cycle gadget follows, and choosing a page with the gadget moves the checkmark | never |
| | Update Now | U | reads the page and samples memory at once, as the Update button | never |
| | Clear Graph | | forgets the memory history and starts the graph again | on every page but Memory |
| Settings | Update Rate > Every Second, Every 2 Seconds, Every 5 Seconds, Paused | 1 2 5 0 | four sub-items, one checked: the time between updates | never |

There is no Edit menu and no Print item; Settings has no Save Settings,
since nothing is kept between runs.

![The Volumes and assigns page](volumes.png)
The Volumes and assigns page: volumes with their sizes, assigns with their
targets (`LIBS:` has a second directory), late assigns, devices.

![Project > Save As... with the ASL file requester](saveas.png)
Project > Save As..., picked with the mouse: the ASL requester in save mode
on `RAM:sysmon.txt`, where the Save As before it wrote the file listed.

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

The executable is `target/m68020-unknown-amigaos/release/sysmon`. The pure
logic (formatting, tables, sorting, the layout tree, the menu table, the
graph's history) has host tests, run with a stable host toolchain:
`cargo test --target aarch64-apple-darwin` (19 pass).

## Testing

`--selftest` opens the real window and drives it without a user: it shows
every page and checks what must be on it, places the layout at its smallest
size, reads the graph's pixels back, waits for two real timer ticks, clicks
the cycle gadget and the Update button with real left clicks written into
the input stream (`input.device`), sizes the window seven times and checks
the gadgets after each (and once below its minimum, which Intuition
refuses), finds every menu item by its menu number and checks its
checkmark and ghosting 36 times, picks menu items (one at a time and
several in one go, through the handler of an `IDCMP_MENUPICK`), saves the
report and reads it back, quits through the menu and through Ctrl-C, then
does it all three times more and compares free memory.

Results of this build under FS-UAE:

| System | `--selftest` |
| --- | --- |
| A1200 68020, Kickstart 3.2 with disk libraries | PASS, rc 0, 34 steps; locale grouping; Save As enabled |
| A1200 68020, Kickstart 3.0, ROM only | PASS, rc 0, 34 steps; no locale, no asl: Save As ghosted |
| A3000 68030/68882, Kickstart 2.04, ROM only | PASS, rc 0, 34 steps; cycle page and list row not readable (V37), so not checked after a resize or pick |

On all three the window opened 640 by 202 on the 640 by 256 screen, its
minimum was 372 by 148, and free memory was the same after each of the four
runs.

Real input, on 3.2 under FS-UAE with the emulator's mouse driven from the
host, three boots: the cycle gadget clicked through all nine pages, each
drawn as the shots above show; the Update button clicked; with the right
mouse button, View > Memory (the page and the cycle gadget followed),
Settings > Update Rate > Every 5 Seconds (the checkmark moved, the status
line then measured 5 s) and > Paused, Project > Save (the status line said
"Saved 8,652 bytes to RAM:sysmon.txt"), Project > Save As... (the requester
opened in save mode on `RAM:sysmon.txt`; OK wrote 8,796 bytes, which the
next Save As listed in `RAM:`; Cancel changed nothing), Project > About...
(OK closed it) and Project > Quit Sysmon... (the program ended, rc 0). Not
tried: keyboard shortcuts, typing a file name, sizing or closing the window
with the mouse.

Miggy1200: pending for this build.

## How it uses amiga-sys

sysmon shows these areas of the L1 crate `amiga-sys`: an Intuition window
on a locked public screen; GadTools gadgets, menus and their changes
(`ClearMenuStrip`, `MenuItemMut`, `ResetMenuStrip`, `OnMenu`, `OffMenu`);
Exec device I/O (`timer.device` through `DeviceRequest`); the ASL file
requester with typed tags; the DOS list through its lock guard; text
measured on a RastPort without a bitmap, and a font the window keeps;
`timer.device`, `expansion.library`, `battclock.resource`, `utility.library`
and `locale.library` vectors.

`unsafe` blocks, before and after the move to the new safe L1 APIs:

| File | Before | After |
| --- | --- | --- |
| `src/ui.rs` | 12 blocks | 3 blocks |
| `src/sys.rs` | 27 blocks, 5 `unsafe fn` | 25 blocks, 4 `unsafe fn` |
| the other seven files | none | none |

Gone: the hand-made `timer.device` request and its `Drop`, the read of
`GfxBase->DefaultFont`, the scratch bitmap for measuring text, setting the
font in every drawing guard, the raw `AslRequest` and `FileRequester` read,
the raw `NextSelect` write, and the raw walk of the DOS list.

What is left, and why `amiga-sys` has no safe form for it:

| Where | Blocks | What | Why |
| --- | --- | --- | --- |
| `ui.rs` `Hand` | 3 | the self-test's `input.device` request: `OpenDevice`, `DoIO` of `IND_WRITEEVENT`, `CloseDevice` | `input.device` has no safe command set by design: the event lies outside the request and reaches every program |
| `sys.rs` Exec lists | 13, 1 `unsafe fn` | walking `LibList`, `DeviceList`, `ResourceList`, `PortList`, `SemaphoreList`, `MemList` and each region's free chunks under `Forbid` | no safe list walker for ExecBase's lists |
| `sys.rs` tasks | 4, 1 `unsafe fn` | `TaskReady` and `TaskWait` under `Disable`, a copy of each task and its CLI's command name | as above; `Disable` itself is `unsafe` |
| `sys.rs` names | 3, 2 `unsafe fn` | copying a node's C string name and a BSTR | no safe reader for names in system structures |
| `sys.rs` `NoRequesters` | 2 | setting and restoring `pr_WindowPtr` to -1 while volumes are asked for their size | no accessor for the process's fields |
| `sys.rs` hardware | 2 | `AttnFlags`, `VBlankFrequency`, `PowerSupplyFrequency`, `ChipRevBits0`, `DisplayFlags`, library versions | no accessors for these base fields |
| `sys.rs` locale | 1 | `loc_GroupSeparator` and `loc_Grouping` | no accessor for the `Locale` structure |

## Limits

- At most 256 tasks, nodes or DOS entries a page, and names cut at 47
  bytes: nothing is allocated while task switching is forbidden.
- The running task's free stack is measured from a local variable, not
  `tc_SPReg`.
- Resources show no version or open count: a resource base need not be a
  library.
- Numbers are grouped by the locale's separator and group sizes only;
  `FormatString` needs a register-argument hook, which Rust cannot write
  without assembly.
- Volume sizes are asked only of volumes whose handler runs, with system
  requesters off, so an absent disk shows "not available".
- The chip set is `ChipRevBits0` as found: the emulated A1200 reports ECS
  (no `SetPatch` ran; not verified as the cause).
- Under V37 the list goes back to its top on each update and resize
  (`GT_GetGadgetAttrsA` is V39), and the menus have the old look.
- The rows use the system default font, which must be fixed-width
  (otherwise topaz 8); the gadgets use the screen's font.
- Not tested: keyboard shortcuts, proportional or non-topaz screen fonts,
  screens other than 640 by 256, starting from Workbench, real hardware.
