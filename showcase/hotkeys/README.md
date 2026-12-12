# hotkeys

A Commodities Exchange program for AmigaOS 2.04 and later that binds hotkeys
to shell commands, typed text, windows and screens to bring forward, and
ARexx commands; for anyone who wants one key press to do a routine job.

![The settings window with five bindings loaded](screenshot.png)
The settings window with the sample bindings loaded and the second one
chosen, AmigaOS 3.2 under FS-UAE (A1200, 68020).

## Features

- Five kinds of action: `run` a shell command in the background, `insert`
  text as if typed, bring a `window` (by the start of its title) or a public
  `screen` to the front, send a `rexx` command to another program's port.
- A resizable GadTools settings window: the list of bindings, Capture (the
  next key press anywhere names the hotkey), Add, Remove, Test, Save, Help,
  and a status line. Style Guide menus with Undo, Open... and Save As...
- An ARexx port, `HOTKEYS`; Exchange can show, hide, enable, disable and
  remove it; a second start shows the window of the first.
- AmigaGuide help (`hotkeys.guide`); `hotkeys.cd` for translations.

## Using it

```
hotkeys [CX_PRIORITY n] [CX_POPKEY keys] [CX_POPUP YES|NO] [CONFIG file]
hotkeys --selftest
```

From Workbench the same four names are tool types of the icon; from the
shell the icon's tool types are read too and the arguments win. Settings >
Save Settings writes them back to the icon. Ctrl-C quits.

| Setting | Default | |
| --- | --- | --- |
| `CX_PRIORITY` | 0 | place among the commodities |
| `CX_POPKEY` | `ctrl alt h` | hotkey that opens the settings window |
| `CX_POPUP` | `NO` | open the window at the start |
| `CONFIG` | `S:hotkeys.cfg` | file of bindings |

The configuration file is text, one binding per line, `#` for comments.
Hotkeys are commodities input descriptions; in `insert`, `\n` is Return,
`\t` Tab, `\s` a space at either end, `\\` a backslash.

```
"ctrl alt t" run NewShell
"ctrl alt m" insert Best regards,\nMaria
"ctrl alt s" window AmigaShell
"ctrl alt w" screen Workbench
"ctrl alt g" rexx GOLDED.1 SAVE ALL
```

ARexx port `HOTKEYS`: `LIST`, `ADD "<keys>" "<action>"`, `REMOVE n`,
`TRIGGER n`, `ENABLE`, `DISABLE`, `SAVE`, `VERSION`, `QUIT`. A failed
command returns 10 with a reason in `RC2`: 1 unknown command, 2 bad
arguments, 3 no such binding, 4 bad hotkey, 5 bad action, 6 cannot save,
7 action failed.

Needs `commodities.library` V37 in `LIBS:`; without it the program says so
and returns 20. Without `rexxsyslib.library` there is no ARexx port, without
`asl.library` V38 Open... and Save As... are ghosted, without `icon`,
`locale` or `amigaguide.library` there are no tool types, no translations
or no help.

## Menus on screen

| Menu | Items |
| --- | --- |
| Project | Open... (A-O), Save (A-S), Save As... (A-A), Hide, About..., Quit Hotkeys... (A-Q) |
| Edit | Erase, Undo (A-Z) |
| Hotkey | Add, Remove, Test, Capture, Enabled? |
| Settings | Popup at Start?, Save Settings |

Items that cannot be used now are ghosted (Save with nothing to save,
Remove, Test and Erase with no binding selected, Undo with nothing to undo,
Capture while one waits); the checkmarks follow ARexx and Exchange as well.
Quit asks only when bindings are not saved. Undo has one level and undoes
itself. Several items picked in one go (`NextSelect`) are all done. The
menus have not changed in this round; the picture is from the last one.

![Each menu pulled down under FS-UAE on AmigaOS 3.2](menus.png)

## Building

```
cargo build --release
```

with the Novus toolchain and `AMIGA_NDK` set to the NDK 3.2 directory (the
target is set in `.cargo/config.toml`). The executable is
`target/m68020-unknown-amigaos/release/hotkeys`, 446,480 bytes in the
2026-12-11 build; copy `hotkeys.guide` next to it.

## Testing

`cargo test --target aarch64-apple-darwin` (a stable host toolchain): the 21
unit tests of the parsers, the layout tree and the menu table pass.

`hotkeys --selftest` (or `SELFTEST`) drives the real program and prints one
line per step, then `PASS selftest` or `FAIL selftest: why`. It checks key
map round trips, tool types, the window's layout at its minimum and after
resizes (also in another font), the menus by their real flags, and free
memory after rounds of resizes and windows. With commodities it starts the
broker, presses hotkeys in the input stream (`AddIEvents`), reads typed text
back from the input stream and a string gadget, works every gadget and menu
handler, sends every ARexx command and 11 bad ones from a second port, runs
the event loop until a hotkey sends `QUIT` to its own port, and checks that
the broker and the port are gone and the memory is back.

Results under emulation (FS-UAE, A1200, 68020):

| System | Result |
| --- | --- |
| AmigaOS 3.2, full install, `hotkeys.guide` beside it | `PASS selftest: 31 steps` |
| the same, without the guide | `PASS selftest: 30 steps, 1 skipped` (help) |
| Kickstart 3.0, ROM only | `PASS selftest: 14 steps, 1 skipped` (no commodities.library) |
| Kickstart 2.04, ROM only | `PASS selftest: 14 steps, 1 skipped` (no commodities.library) |

By hand, with real mouse and keyboard input on AmigaOS 3.2 under FS-UAE at
normal speed: Capture clicked, then Ctrl-Shift-K pressed, named the hotkey
`shift ctrl k` and moved the cursor to Action; `insert typed` and Add added
the line; with the Hotkey field active, Ctrl-Shift-I (an `insert` binding)
typed `Hello from hotkeys` into it; a line chosen and Test brought Workbench
forward; Remove, then Edit > Undo, brought the line back; Hotkey > Enabled?
switched the hotkeys off and on; About... and its OK; Project > Open...
showed the ASL requester in `SYS:` with the file's name, and Esc cancelled
it; Project > Save wrote the file; Ctrl-Shift-T (`run NewShell`) opened a
Shell, where `RexxMast` and `rx hk.rexx` talked to the port (below); the
pop key brought the window back with the binding ARexx had added; Help
opened `hotkeys.guide`. The probe used Ctrl-Shift hotkeys because FS-UAE
takes Ctrl-Alt with a key for its own shortcuts.

![A Shell running an ARexx script against the HOTKEYS port](arexx.png)
`rx hk.rexx` from a Shell: `VERSION`, `ADD` and `LIST` answered by the port
`HOTKEYS`, AmigaOS 3.2 under FS-UAE. The script:

```
/* hk.rexx: talks to the hotkeys commodity through its port HOTKEYS */
options results
address HOTKEYS
'VERSION'
say 'VERSION gives' result
'ADD "ctrl alt d" "insert Hello from ARexx"'
say 'ADD gives rc' rc
'LIST'
say result
```

Miggy1200 (68020, AmigaOS 3.2.3), 2026-12-11 build: `--selftest` PASS,
31 steps, return code 0.

## How it uses amiga-sys

It shows commodities (broker, filters, senders, translators, the tap,
`AddIEvents`, `MatchIX`), ARexx host and client on one `rexxsyslib::Port`,
GadTools gadgets and new-look menus on a `Window` that owns them, the ASL
file requester, icon tool types, `ReadArgs`, keymap, locale and AmigaGuide.
All of it goes through `amiga-sys`; the window is laid out by
`amiga::layout` (`src/layout.rs`).

`unsafe` blocks before and after this round:

| File | Before | After |
| --- | --- | --- |
| `src/os.rs` | 40 and one `unsafe fn` | 7 |
| `src/gadgets.rs` | 1 | 0 |
| the other ten | 0 | 0 |

The broker and its objects, the ARexx port and its messages, tool types, the
file requester, text measuring and the self-test's menu chain now use the
guards of `amiga-sys`. What is left, all in `src/os.rs`:

| Where | What | Why `amiga-sys` has no safe form |
| --- | --- | --- |
| `run_detached` | `SystemTagList` | only the raw vector exists |
| `pop_window` | `LockIBase` and the walk of Intuition's screen and window lists | the lists belong to Intuition; reading them needs its lock |
| `pop_window` | `WindowToFront`, `ActivateWindow`, `ScreenToFront` on the window found | it is another program's window, not a `Window` guard |
| `started_from_workbench` | `pr_CLI` of the own `Process` | no accessor for the process structure |
| `shell_args` (two) | the string and the number `ReadArgs` stored | `ReadArgs` fills an array of raw pointers |
| `open_catalog` | `OpenCatalogA` | the file must be a catalog of this program's `hotkeys.cd` |

## Limits

- Text is typed with `MapANSI` and `AddIEvents`; a character the key map
  cannot type fails the action.
- Any message at the port as long as a `RexxMsg` is taken for one:
  `IsRexxMsg` turns away commands other programs make with `CreateRexxMsg`.
- While a requester of the program is open (About..., the question before
  Quit, the file requester) it serves nothing else; a hotkey pressed
  meanwhile acts when the requester is answered.
- The window needs room for its smallest size (588 by 133 inside the
  borders with a 9-high font); on a smaller screen it does not open, and the
  program says so. This has not been run.
- Resizing keeps the selected line, from V39 in view, but not how far the
  list was scrolled. Before V39 a list cannot be told to select no line, so
  after Remove on 2.04 a line may stay marked.
- Not tried by hand: Quit, Save As..., Save Settings and choosing a file in
  the ASL requester (the self-test answers them in place of the user).
- Not tested: a start from Workbench, a translated catalog, a disk-based
  2.04 or 3.0 with `commodities.library` (so the V37 fallback for `MatchIX`
  and the menus below 3.2 have not run with the commodity), real hardware.
