# hotkeys

A Commodities Exchange program for AmigaOS, written in Rust with the Novus
toolchain. It binds hotkeys to shell commands, typed text, windows and
screens to bring forward, and ARexx commands. It has a GadTools settings
window with Style Guide menus, an ARexx port called `HOTKEYS`, AmigaGuide
help and locale strings.

It is an ordinary `std` Rust program, about 4,800 lines (3,350 without the
self-test and the unit tests), that builds to a 467 KB executable for a 68020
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

## Menus

The window's menus follow the Amiga User Interface Style Guide: Project,
Edit, the program's own menu, Settings; the guide's order and shortcuts in
each; `...` on what opens a requester; toggles as checkmark items ending in
`?`, apart from the plain items; items that cannot be used ghosted, never
removed. They are new-look menus, built the C way from a `NewMenu` array
(`src/menus.rs` is the table, `menu_array` in `src/gadgets.rs` the array)
with `CreateMenusA`, `LayoutMenusA` and `SetMenuStrip`.

| Menu | Item | Key | What it does | Ghosted when |
| --- | --- | --- | --- | --- |
| Project | Open... | O | asks for a file of bindings, makes them the bindings and the file the configuration file | `asl.library` V38 is not there |
| | Save | S | writes the bindings to the configuration file | nothing changed since they were saved or loaded |
| | Save As... | A | asks for a file, makes it the configuration file and writes it | `asl.library` V38 is not there |
| | Hide | | closes the window; the commodity keeps running | |
| | About... | | shows name and version | |
| | Quit Hotkeys... | Q | ends the program; asks Save, Discard or Cancel first, but only if bindings are not saved | |
| Edit | Erase | | removes the selected binding | no binding is selected |
| | Undo | Z | takes back the last change to the bindings (Add, Remove, Erase, Open, also by ARexx); Undo again brings it back | the bindings were not changed |
| Hotkey | Add | | adds the two fields as a binding | |
| | Remove | | removes the selected binding | no binding is selected |
| | Test | | does what the Action field says | no binding is selected |
| | Capture | | the next key press names the hotkey | a capture is waiting for its key |
| | Enabled? | | toggle: all hotkeys on or off | |
| Settings | Popup at Start? | | toggle: `CX_POPUP` | |
| | Save Settings | | writes `CX_PRIORITY`, `CX_POPKEY`, `CX_POPUP` and `CONFIG` to the tool types of the program's icon, keeping its other tool types | `icon.library` is not there |

The menus are updated as C does it. After everything that happens, by
whatever route, `App::menu_state` says which items can be used and which
toggles are on, and `Panel::set_menu` compares that with the items' real
flags: an item that differs is ghosted with `OffMenu` or made available
with `OnMenu`; a checkmark that differs (the hotkeys were switched off by
ARexx or by Exchange) is changed between `ClearMenuStrip` and
`ResetMenuStrip` with `MenuItemMut::set_flags`. A `MENUPICK` is followed
along `NextSelect`, so every item picked in one go is done.

Choices that are the guide's or this program's:

- Hide. The guide gives Hide (with Reveal... and Close) to programs with
  several projects. It is here because its meaning fits a commodity: the
  window goes, the work stays, and Exchange or the pop key reveal it. There
  is no Reveal...: without a window there is no menu to hold it.
- No Cut, Copy and Paste. `amiga-sys` has no safe way to the clipboard
  (`iffparse.library`'s `OpenClipboard` and `InitIFFasClip` are `unsafe`
  only), and an Edit menu whose items did not use the clipboard would not
  be the guide's.
- No Create Icons?: Save writes a text file and no icon.
- Undo is real: one level, and it undoes itself. There is no Redo item.
- Only the guide's shortcuts are used; the Hotkey and Settings items have
  none. The window had no key shortcuts before, so none had to move.
- The guide does not say whether Open asks about unsaved bindings. It does
  not ask here: Undo brings them back.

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
as they were, and the menu strip as it was. One thing the tree does not say is marked `// amiga-layout:`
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
| `asl.library` V38 | Open... and Save As... are ghosted |

`MatchIX` is a V38 vector; on V37 the program compares code and qualifiers
itself. Nothing else is newer than V37.

## Build

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/hotkeys`.

## Test

`cargo test --target aarch64-apple-darwin` runs 21 unit tests on the
development machine: 11 of the configuration, command and key-name parsers,
5 of the layout tree (the minimum in two fonts, an area smaller than the
minimum, the label column, the equal buttons, the list taking all spare
room) and 5 of the menu table (every command one item, its menu number,
the guide's shortcuts and no others, bars between groups and around
toggles).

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

Four steps are about the menus. Three run on the real window on every
system: the strip is the window's (`Window.MenuStrip`), each of the 15
items is found by its menu number with `ItemAddress` and nothing is found
where a bar or no item is; each item, picked by its `FULLMENUNUM` through
the function a `MENUPICK` goes to, arrives as its command, and a ghosted
one does not; four items are ghosted and made available again and their
real `ITEMENABLED` flags read each time; three items linked by `NextSelect`
all arrive; two checkmarks are set and cleared in four turns of
`ClearMenuStrip`, `set_flags`, `ResetMenuStrip`, the real `CHECKED` flags
read after each; after each of three resizes the strip is attached, ghosts
and checkmark as before; and four windows are opened, used that way and
closed with the free memory compared. The fourth step needs the commodity:
every menu command through `App::poll`, with the items' flags read as the
selection, the unsaved changes, Undo and Capture change, the checkmarks
followed through ARexx `ENABLE` and Exchange's disable, and Right-Amiga S
pressed in the input stream, which comes back from Intuition as a real
`MENUPICK` and saves.

Results seen, under emulation (A1200, 68020):

| System | Result |
| --- | --- |
| AmigaOS 3.2, full install | `PASS selftest: 31 steps`, rc 0; every memory step (12 resizes; 4 windows with menus; a start, use and stop of the commodity): 0 bytes less free |
| the same, `SELFTEST CX_PRIORITY 3 CX_POPKEY "ctrl alt j" CX_POPUP yes` | `PASS selftest: 31 steps`, settings read by `ReadArgs` |
| the same, bad shell arguments | usage and the reason, rc 20 |
| Kickstart 3.0, ROM only | `PASS selftest: 14 steps, 1 skipped` (no commodities.library; the five layout steps and the three menu steps of the window run); normal start: message, rc 20 |
| Kickstart 2.04, ROM only | `PASS selftest: 14 steps, 1 skipped`; normal start: message, rc 20 |

On all three the screen's font was 9 high: the window's smallest inner size
was 588 by 133, and 476 by 124 with the gadgets in topaz 8. At the
minimum the list's leaf is 49 high; the list gadget is 49 high on 3.0 and
3.2 and 31 on 2.04, where the box naming the selected line is below it. Asked for 30 by
20 less than the minimum, the window went to exactly the minimum. On 3.0 and
3.2 the list gadget was asked for its selected line after each resize
(`GT_GetGadgetAttrsA`); on 2.04, where it cannot be asked, only the
program's own record of it was checked.

Nobody has looked at the window or its menus: the tests compare rectangles,
gadget contents and menu items' flags, not pixels. The frame sizes of the
GadTools kinds (how much wider and taller than its text a button, a string
gadget, a text display and a list must be) are constants in
`src/layout.rs`, chosen and not measured.

Not tested: the requesters themselves. In the self-test nobody can answer
one, so About..., the question Quit asks, and the file requester of Open...
and Save As... are answered by the test where the program would show them
(`App::script`); `EasyRequestArgs` and `AslRequest` have not run in this
program. Also not tested: a pick with the mouse (the `NextSelect` chain of
the test is written by the test), a start from Workbench, a translated
catalog, a real disk-based 2.04 or 3.0 system with `commodities.library`
V37/V38 (so the V37 fallback for `MatchIX` has not run, and no menu command
has run below 3.2), real hardware.

## What it shows of the SDK

GadTools and the menus are used through the safe methods of `amiga-sys`,
which have the shape of the C procedure and guards for its order:
`VisualInfo`, `GadgetList`, `Gadget` handles, `WindowGadgets` (the list in
the window), `IMsg`, `Refresh`, `Menus`, `MenuStrip`. A guard borrows what
it is attached to, so the settings window is three layers (`src/gadgets.rs`):
the caller's `Screen`, `VisualInfo` and `NewMenu` array; `Shell`, which owns
the window, the `Menus` and what the gadgets hold; and `Shell::drive`, the
outer half of the event loop, with the `GadgetList` and its `WindowGadgets`
for one size of the window as locals of one loop and the `MenuStrip` as a
local of a loop inside it. `drive` hands a `Panel` to the event loop proper
and gets it back when the size or a checkmark has to change.

All `unsafe` is in two modules: `src/os.rs` (commodities objects, ARexx
messages, public ports, `SystemTagList`, window search, the ASL requester,
an icon's tool types) with 40 unsafe blocks, and `src/gadgets.rs` with 5,
where there were 23. The other ten modules have none. The five:

| Where | Why `amiga-sys` leaves it unsafe |
| --- | --- |
| `Frame::to_front` | `ActivateWindow` has no safe method that takes a `Window` |
| `Frame::clear` | there is no safe `RastPort` of a `Window`, to erase with (`RastPort::from_raw`) |
| `Panel::activate` | `ActivateGadget` has no safe method that takes a `Gadget` and its `WindowGadgets` |
| `Panel::strip_attached` (self-test) | a `Window` does not say which menus are its strip; `Window.MenuStrip` is read |
| `Panel::chain` (self-test) | only a user links menu items; the test writes `NextSelect` |

About 74 vectors are called through safe methods and about 33 only in
unsafe blocks.

| Library | Safe methods | In unsafe blocks |
| --- | --- | --- |
| exec | `CreateMsgPort` `GetMsg` `WaitPort` `FindPort` `FindTask` `Forbid` `Wait` `SetSignal` `AvailMem` | `AddPort` `RemPort` `PutMsg` `ReplyMsg` |
| dos | `Open` `Lock` `Delay` `DateStamp` `ReadArgs` `IoErr` `FilePart` `PrintFault` | `SystemTagList` |
| commodities | `ParseIX` | `CxBroker` `CreateCxObj` `AttachCxObj` `RemoveCxObj` `DeleteCxObj` `DeleteCxObjAll` `ActivateCxObj` `CxObjError` `SetFilterIX` `CxMsgType` `CxMsgID` `CxMsgData` `AddIEvents` `MatchIX` |
| rexxsyslib | `CreateArgstring` | `CreateRexxMsg` `ClearRexxMsg` `DeleteRexxMsg` |
| keymap | `MapRawKey` `MapANSI` | |
| graphics | `OpenFont` `InitBitMap` `InitRastPort` `SetFont` `TextLength` `TextExtent` `EraseRect` | (`RastPort::from_raw` for the window's RastPort) |
| intuition | `LockPubScreen` `ScreenToFront` `OpenWindowTagList` `WindowToFront` `WindowLimits` `ChangeWindowBox` `RefreshWindowFrame` `AddGList` `RemoveGList` `RefreshGList` `SetMenuStrip` `ClearMenuStrip` `ResetMenuStrip` `OnMenu` `OffMenu` `ItemAddress` `EasyRequestArgs`; borders, inner size and the screen's font by the guards' accessors | `LockIBase` `ActivateWindow` `ActivateGadget`, and `WindowToFront` / `ScreenToFront` / `ActivateWindow` on windows found in Intuition's lists |
| gadtools | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_SetGadgetAttrsA` `GT_GetIMsg` `GT_ReplyIMsg` `GT_BeginRefresh` `GT_EndRefresh` `GT_RefreshWindow` `GT_GetGadgetAttrsA` (V39) `CreateMenusA` `LayoutMenusA` `FreeMenus` (the frees by dropping the guards) | |
| asl | `AllocAslRequest` `FreeAslRequest` | `AslRequest` |
| icon | `GetDiskObject` `GetDefDiskObject` `PutDiskObject` `DeleteDiskObject` `FindToolType` `MatchToolValue` | (tool types of a `DiskObject` are read and set by pointer) |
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
- While a requester of the program is open (About..., the question before
  Quit, the file requester) the program serves nothing else: a hotkey
  pressed meanwhile acts when the requester is answered.
- Right-Amiga S pressed late in the self-test, after the window's string
  gadgets had been used, did not arrive as a menu pick (seen once on 3.2);
  pressed before, it did. The cause was not found; an active string gadget
  taking the key is the guess.
- Before V39 a list cannot be told to select no line, so after Remove on
  2.04 the list may still mark a line.
- input.device and console.device are not used directly.
