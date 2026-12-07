# hotkeys

A Commodities Exchange program for AmigaOS, written in Rust with the Novus
toolchain. It binds hotkeys to shell commands, typed text, windows and
screens to bring forward, and ARexx commands. It has a GadTools settings
window, an ARexx port called `HOTKEYS`, AmigaGuide help and locale strings.

It is an ordinary `std` Rust program, about 3,000 lines (2,300 without the
self-test and the unit tests), that builds to a 280 KB executable for a 68020
or better. All AmigaOS access goes through `amiga-sys`.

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

`cargo test --target aarch64-apple-darwin` runs 11 unit tests of the
configuration, command and key-name parsers on the development machine.

`hotkeys --selftest` (or `SELFTEST` as a shell argument) drives the real
program on the Amiga and prints one line per step, then `PASS selftest` or
`FAIL selftest: why`. It presses hotkeys with `AddIEvents`, reads typed text
back from the input stream and from a string gadget, sends every ARexx
command and 11 bad ones from a second port, works every gadget handler, runs
the real event loop until a hotkey sends `QUIT` to its own port, and checks
that the broker and port are gone and free memory is back.

Results seen, under emulation (A1200, 68020):

| System | Result |
| --- | --- |
| AmigaOS 3.2, full install | `PASS selftest: 22 steps`, rc 0; memory step: 0 bytes less free |
| the same, `SELFTEST CX_PRIORITY 3 CX_POPKEY "ctrl alt j" CX_POPUP yes` | `PASS selftest: 22 steps`, settings read by `ReadArgs` |
| the same, bad shell arguments | usage and the DOS fault text, rc 20 |
| Kickstart 3.0, ROM only | `PASS selftest: 6 steps, 1 skipped` (no commodities.library); normal start: message, rc 20 |
| Kickstart 2.04, ROM only | `PASS selftest: 6 steps, 1 skipped`; normal start: message, rc 20 |

Not tested: a start from Workbench, a translated catalog, a real disk-based
2.04 or 3.0 system with `commodities.library` V37/V38 (so the V37 fallback
for `MatchIX` has not run), real hardware.

## What it shows of the SDK

All `unsafe` is in two modules: `src/os.rs` (commodities objects, ARexx
messages, public ports, `SystemTagList`, window search) with 38 unsafe
blocks, and `src/gadgets.rs` (GadTools) with 14. The other eight modules
have none. About 38 vectors are called through safe methods and about 40
only in unsafe blocks.

| Library | Safe methods | In unsafe blocks |
| --- | --- | --- |
| exec | `CreateMsgPort` `GetMsg` `WaitPort` `FindPort` `FindTask` `Forbid` `Wait` `SetSignal` `AvailMem` | `AddPort` `RemPort` `PutMsg` `ReplyMsg` |
| dos | `Open` `Lock` `Delay` `DateStamp` `ReadArgs` `IoErr` `FilePart` `PrintFault` | `SystemTagList` |
| commodities | `ParseIX` | `CxBroker` `CreateCxObj` `AttachCxObj` `RemoveCxObj` `DeleteCxObj` `DeleteCxObjAll` `ActivateCxObj` `CxObjError` `SetFilterIX` `CxMsgType` `CxMsgID` `CxMsgData` `AddIEvents` `MatchIX` |
| rexxsyslib | `CreateArgstring` | `CreateRexxMsg` `ClearRexxMsg` `DeleteRexxMsg` |
| keymap | `MapRawKey` `MapANSI` | |
| intuition | `LockPubScreen` `ScreenToFront` `OpenWindowTagList` `WindowToFront` | `LockIBase` `AddGList` `RemoveGList` `RefreshGList` `ActivateWindow` `ActivateGadget`, and `WindowToFront` / `ScreenToFront` / `ActivateWindow` on windows found in Intuition's lists |
| gadtools | | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_SetGadgetAttrsA` `GT_FilterIMsg` `GT_PostFilterIMsg` `GT_BeginRefresh` `GT_EndRefresh` `GT_RefreshWindow` |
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
- The window layout is fixed for an 8-point font.
- `window` finds a window by the start of its title, ignoring case.
- input.device and console.device are not used directly.
