# hotkeys

A Commodities Exchange program for AmigaOS, written in Rust with the Novus
toolchain. It binds hotkeys to shell commands, typed text, windows and
screens to bring forward, and ARexx commands. It has a GadTools settings
window, an ARexx port called `HOTKEYS`, AmigaGuide help and locale strings.

It is an ordinary `std` Rust program, about 3,700 lines (2,800 without the
self-test and the unit tests), that builds to a 334 KB executable for a 68020
or better. All AmigaOS access goes through `amiga-sys`; the settings window
is laid out by `amiga-layout`.

## Run

```
hotkeys [CX_PRIORITY n] [CX_POPKEY keys] [CX_POPUP YES|NO] [CONFIG file]
hotkeys --selftest
```

From Workbench the same four names are tool types of the icon. The icon's
tool types are read from the shell too; shell arguments win.

| Setting | Default | |
| --- | --- | --- |
| `CX_PRIORITY` | 0 | place among the commodities |
| `CX_POPKEY` | `ctrl alt h` | hotkey that opens the settings window |
| `CX_POPUP` | `NO` | open the window at the start |
| `CONFIG` | `S:hotkeys.cfg` | file of bindings |

The configuration file is text, one binding per line, `#` for comments:

```
"ctrl alt t" run NewShell
"ctrl alt m" insert Best regards,\nMaria
"ctrl alt s" window AmigaShell
"ctrl alt w" screen Workbench
"ctrl alt g" rexx GOLDED.1 SAVE ALL
```

Hotkeys are commodities input descriptions, checked with `ParseIX`. In
`insert`, `\n` is Return, `\t` Tab, `\s` a space at either end, `\\` a
backslash.

The settings window lists the bindings and has Capture (the next key press
anywhere is named in the Hotkey field), Add, Remove, Test, Save and Help.
Exchange can show, hide, enable, disable and remove the program. Starting it
a second time shows the window of the first. Ctrl-C quits.

The window can be resized: the list takes all the room there is. Its
smallest size is the one at which every label, every button and the longest
of the status line's own messages is shown whole, in whatever font the
screen has. A longer status text, such as an error with a file name, is cut
to what fits and shown whole again when the window is wider.

## Layout

`src/layout.rs` is the whole layout, one `amiga-layout` tree:

```rust
column([
    gadget(List).grow(1).step(Size { w: 1, h: line }),
    grid(2, [
        label(Hotkey), row([gadget(Hotkey).grow(1), gadget(Capture)]).gap(8).grow(1),
        label(Action), gadget(Action),
    ]).gap(4),
    row([Add, Remove, Test, Save, Help].map(gadget)).equal().gap(8),
    gadget(Status),
]).gap(4).pad_by(8, 4)
```

Each leaf's smallest size is a text width measured with `TextLength` in the
font the gadgets are made with (the screen's), plus the frame of its GadTools
kind; heights are that font's height plus the frame. No position or size is
written as a number of pixels. The grid makes the two labels one column as
wide as the wider and puts each on the line of its field; the list grows in
whole lines, and what is less than a line stays free at the bottom of the
window. `Node::min` plus the window's borders is the window's smallest size
(`WindowLimits`), and on `IDCMP_NEWSIZE` the gadgets are removed, freed and
made again in the rectangles `Node::rects` gives for the new inner area,
with the list's lines and selected line, both strings and the status line
as they were. One thing the tree does not say is marked `// amiga-layout:`
in the source: a grid has one gap for both directions, so each label
carries 4 pixels of space to end 8 before its field, where GadTools writes
it.

ARexx port `HOTKEYS`: `LIST`, `ADD "<keys>" "<action>"`, `REMOVE n`,
`TRIGGER n`, `ENABLE`, `DISABLE`, `SAVE`, `VERSION`, `QUIT`. A failed
command returns 10 with a reason in `RC2`: 1 unknown command, 2 bad
arguments, 3 no such binding, 4 bad hotkey, 5 bad action, 6 cannot save,
7 action failed.

`hotkeys.guide` goes next to the program (`PROGDIR:`). `hotkeys.cd` is the
catalog description for translations (`hotkeys.catalog`).

## Minimum system

AmigaOS 2.04 (V37) with `commodities.library` V37 in `LIBS:`. Without it the
program says so and exits with 20. Optional, each one checked at start and
done without:

| Library | Without it |
| --- | --- |
| `rexxsyslib.library` V37 | no ARexx port; `rexx` actions fail with the reason |
| `icon.library` V37 | no tool types |
| `locale.library` V38 | built-in English strings |
| `amigaguide.library` V37 | the Help button says there is no help |

`MatchIX` is a V38 vector; on V37 the program compares code and qualifiers
itself. Nothing else is newer than V37.

## Build

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/hotkeys`.

## Test

`cargo test --target aarch64-apple-darwin` runs 16 unit tests on the
development machine: 11 of the configuration, command and key-name parsers
and 5 of the layout tree (the minimum in two fonts, an area smaller than the
minimum, the label column, the equal buttons, the list taking all spare
room).

`hotkeys --selftest` (or `SELFTEST` as a shell argument) drives the real
program on the Amiga and prints one line per step, then `PASS selftest` or
`FAIL selftest: why`. It presses hotkeys with `AddIEvents`, reads typed text
back from the input stream and from a string gadget, sends every ARexx
command and 11 bad ones from a second port, works every gadget handler, runs
the real event loop until a hotkey sends `QUIT` to its own port, and checks
that the broker and port are gone and free memory is back.

Five steps are about the layout, on the real window: at its smallest size
every leaf is inside the borders, none overlaps another, none is below its
measured size, and every GadTools gadget is in its leaf; `ChangeWindowBox`
to five sizes, larger and smaller, after each of which the gadgets are where
the tree puts them and hold what they held; a size below the minimum, which
Intuition does not give; the same with the gadgets in the other ROM font,
topaz 8 or 9; and 12 more resizes with the free memory compared.

Results seen, under emulation (A1200, 68020):

| System | Result |
| --- | --- |
| AmigaOS 3.2, full install | `PASS selftest: 27 steps`, rc 0; memory steps: 0 bytes less free after 12 resizes, and after a start, use with 3 resizes, and stop |
| the same, `SELFTEST CX_PRIORITY 3 CX_POPKEY "ctrl alt j" CX_POPUP yes` | `PASS selftest: 27 steps`, settings read by `ReadArgs` |
| the same, bad shell arguments | usage and the reason, rc 20 |
| Kickstart 3.0, ROM only | `PASS selftest: 11 steps, 1 skipped` (no commodities.library; all five layout steps run); normal start: message, rc 20 |
| Kickstart 2.04, ROM only | `PASS selftest: 11 steps, 1 skipped`; normal start: message, rc 20 |

On all three the screen's font was 9 high: the window's smallest inner size
was 588 by 133, and 476 by 124 with the gadgets in topaz 8. At the
minimum the list's leaf is 49 high; the list gadget is 49 high on 3.0 and
3.2 and 31 on 2.04, where the box naming the selected line is below it. Asked for 30 by
20 less than the minimum, the window went to exactly the minimum. On 3.0 and
3.2 the list gadget was asked for its lines and selected line after each
resize (`GT_GetGadgetAttrsA`); on 2.04, where it cannot be asked, only the
program's own record of them was checked.

Nobody has looked at the window: the tests compare rectangles and gadget
contents, not pixels. The frame sizes of the GadTools kinds (how much wider
and taller than its text a button, a string gadget, a text display and a
list must be) are constants in `src/layout.rs`, chosen and not measured.

Not tested: a start from Workbench, a translated catalog, a real disk-based
2.04 or 3.0 system with `commodities.library` V37/V38 (so the V37 fallback
for `MatchIX` has not run), real hardware.

## What it shows of the SDK

All `unsafe` is in two modules: `src/os.rs` (commodities objects, ARexx
messages, public ports, `SystemTagList`, window search) with 38 unsafe
blocks, and `src/gadgets.rs` (GadTools) with 23. The other nine modules
have none. About 48 vectors are called through safe methods and about 41
only in unsafe blocks.

| Library | Safe methods | In unsafe blocks |
| --- | --- | --- |
| exec | `CreateMsgPort` `GetMsg` `WaitPort` `FindPort` `FindTask` `Forbid` `Wait` `SetSignal` `AvailMem` | `AddPort` `RemPort` `PutMsg` `ReplyMsg` |
| dos | `Open` `Lock` `Delay` `DateStamp` `ReadArgs` `IoErr` `FilePart` `PrintFault` | `SystemTagList` |
| commodities | `ParseIX` | `CxBroker` `CreateCxObj` `AttachCxObj` `RemoveCxObj` `DeleteCxObj` `DeleteCxObjAll` `ActivateCxObj` `CxObjError` `SetFilterIX` `CxMsgType` `CxMsgID` `CxMsgData` `AddIEvents` `MatchIX` |
| rexxsyslib | `CreateArgstring` | `CreateRexxMsg` `ClearRexxMsg` `DeleteRexxMsg` |
| keymap | `MapRawKey` `MapANSI` | |
| graphics | `OpenFont` `InitBitMap` `InitRastPort` `SetFont` `TextLength` `TextExtent` `EraseRect` | (`RastPort::from_raw` for the window's RastPort) |
| intuition | `LockPubScreen` `ScreenToFront` `OpenWindowTagList` `WindowToFront` `WindowLimits` `ChangeWindowBox` `RefreshWindowFrame` | `LockIBase` `AddGList` `RemoveGList` `RefreshGList` `ActivateWindow` `ActivateGadget`, and `WindowToFront` / `ScreenToFront` / `ActivateWindow` on windows found in Intuition's lists |
| gadtools | | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_SetGadgetAttrsA` `GT_FilterIMsg` `GT_PostFilterIMsg` `GT_BeginRefresh` `GT_EndRefresh` `GT_RefreshWindow` `GT_GetGadgetAttrsA` (V39) |
| icon | `GetDiskObject` `GetDefDiskObject` `PutDiskObject` `DeleteDiskObject` `FindToolType` `MatchToolValue` | (tool types of a `DiskObject` are set by pointer) |
| locale | `GetCatalogStr` | `OpenCatalogA` |
| amigaguide | `OpenAmigaGuideAsyncA` `AmigaGuideSignal` `GetAmigaGuideMsg` `SetAmigaGuideContextA` `SendAmigaGuideContextA` | |
| utility | `Amiga2Date` | |

## Limits

- Text is typed with `MapANSI` and `AddIEvents`, because `InvertString` is
  in `amiga.lib`, which is C. Characters the key map cannot type fail the
  action.
- `IsRexxMsg` is not asked: it turned away messages made with
  `CreateRexxMsg` by another program (seen on rexxsyslib 47.2). Any message
  at the port as large as a `RexxMsg` is taken for one.
- `ParseIX` accepts some descriptions with a wrong key code (`alt ,`);
  Capture offers only names that `ParseIX` and `MatchIX` read back as the
  key pressed.
- The window needs a screen with room for its smallest size (588 by 133
  inside the borders with the font of the tests); on a smaller one it does
  not open, and the program says so. This path has not been run.
- Resizing keeps the list's selected line, and from V39 keeps it in view,
  but not how far the list was scrolled.
- `window` finds a window by the start of its title, ignoring case.
- input.device and console.device are not used directly.
