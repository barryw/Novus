# filer

A two-pane directory utility for AmigaOS 2.04 and later, with a batch mode
for the shell: for Amiga users, and for anyone who wants to see a whole
GadTools program written in Rust with Novus and its `amiga-sys` crate.

![filer with DH0: in the left pane and DH0:Libs in the right](screenshot.png)
The window on AmigaOS 3.2 under emulation (FS-UAE, 68020): two entries
selected on the left, 68040.library chosen on the right.

## Features

- Two panes, each with a path field, a list (name, size, date, and bits and
  comment as the width allows) and a status line ("» 1 of 77 selected, 2047M
  free"); `»` marks the active pane and selected entries.
- A click selects or deselects an entry, a double click enters a directory
  or shows a file's information. Commands work on the selected entries of
  the active pane, or on the entry clicked last.
- Copy and Move to the other pane, directories with all they hold, with a
  progress window that can cancel; Rename, Delete (after asking), MakeDir,
  Protect (`rwed`, or `+s-d` to change some bits), Comment, Select by
  AmigaDOS pattern, Parent, Root, Refresh.
- An Info window (size, bits, date, comment, the icon's default tool and tool
  types); one button per mounted volume; Choose Directory... with ASL.
- A pane follows its directory: a file another program adds or removes
  appears or goes (DOS notification).
- An object's `.info` file goes along with it, and Workbench is told. Copies
  keep date, protection bits and comment.
- Started from Workbench it reads its icon's tool types; "Save Settings"
  writes them back. Icons dropped on a pane make it show that drawer.
- The window can be sized; its gadgets are laid out again for the new size
  and keep what they showed. Errors come as requesters with AmigaDOS's text.

## Using it

From the Shell:

```
filer                                   the two-pane window
filer COPY FROM/A,TO/A,ALL/S,QUIET/S    copy a file or, with ALL, a directory
filer LIST DIR,PAT/K,SORT/K             list a directory; SORT is name, size or date
filer DELETE FILE/M/A,ALL/S,FORCE/S     delete files, patterns and, with ALL, directories
filer --selftest                        test the program without a user
```

The window opens on the default public screen, as large as the screen
allows, with `SYS:` on the left and `RAM:` on the right. The batch commands
return 0, 5 when stopped with Ctrl-C, 10 when the operation failed and 20
for arguments that do not fit the template; an unknown command prints the
usage and returns 5.

From Workbench the tool types of filer's icon are read: `LEFT` and `TOP`
place the window, `LEFTDIR` and `RIGHTDIR` name the start directories,
`ICONS=NO` leaves the `.info` files out of the lists. Icons selected together
with filer's are shown in the panes instead.

| Button | Key | Does |
| --- | --- | --- |
| Copy, Move | `c`, `m` | to the other pane's directory |
| Rename | `n` | the first chosen entry, with its icon |
| Delete | `d`, Del | after asking |
| MakeDir | `k` | in the active pane |
| Protect, Comment | `p`, `o` | the protection bits, the file comment |
| Info | `i` | the Info window |
| Parent, Root | `a` or `/`, `r` | go up |
| Select | `s` | by pattern, such as `#?.info` |
| Refresh | `f` | read both directories again |

Tab makes the other pane the active one, `+` and `-` select all or none,
`.` shows or hides the `.info` files. In a text requester Return is OK and
Esc Cancel. Ctrl-C and the close gadget quit without asking.

## Menus on screen

The menus follow the Amiga Style Guide: Project first, Settings last, `...`
on items that open a requester, unusable items ghosted, never removed. The
Right-Amiga keys are in brackets.

| Menu | Items |
| --- | --- |
| Project | About... (`?`), Quit Filer... (`Q`, asks first) |
| Files | Copy (`Y`), Move (`M`), Rename... (`E`), Delete... (`D`), MakeDir... (`K`), Protect... (`B`), Comment... (`G`), Info... (`I`) |
| Select | All (`H`), None (`J`), Pattern... (`W`) |
| Panes | Parent (`U`), Root (`R`), Choose Directory... (`L`), Other Pane (`T`), Refresh (`F`) |
| Settings | Show Icons? (checkmark), Save Settings |

The file commands are ghosted while nothing is chosen, Parent and Root at
the root of a volume, Choose Directory... without asl.library, Save
Settings when filer was not started from an icon, and every item while a
requester or an operation has the program. A pick of several items in one
go runs each, in the order picked.

![Each menu pulled down under FS-UAE on AmigaOS 3.2](menus.png)

The Info window, and the ASL requester of Choose Directory...:
![The Info window for DH0:Libs/68040.library](info.png) ![The ASL drawer requester opened on DH0:Libs](choose.png)

## Building

With the Novus toolchain and `AMIGA_NDK` set to an NDK 3.2 directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/filer` (464,548
bytes in the 2026-12-11 build). On the development machine
`cargo test --target aarch64-apple-darwin` runs the 17 unit tests of the
plain modules (`text`, `entry`, `layout`); all pass.

## Testing

`filer --selftest` builds a tree in `RAM:` (nested directories, a
70,000-byte file, a file with comment, bits and a 1991 date, an icon), opens
the real window on it and feeds the program's handlers the events the window
would deliver, answering real requesters from a script. It covers sizing the
window (gadgets inside the borders, none overlapping, contents and scroll
position kept), the menus (items by menu number, ghosting, the checkmark, a
two-item pick), every file command compared byte for byte, notification, a
synthetic AppMessage, volumes, the batch commands, tool types and the error
paths. It runs twice and compares free memory around the second pass and
five more windows with menus.

Results under emulation (A1200 or A3000 with a 68020, started from the
startup-sequence, no Workbench running), 63 steps a pass:

| System | Result |
| --- | --- |
| AmigaOS 3.2 (V47) with its disk libraries | `PASS selftest`, 127 of 127 checks, free memory equal before and after |
| Kickstart 3.0 (V39), ROM only | `PASS selftest`, 127 of 127, free memory equal; no asl.library, so Choose Directory... is ghosted |
| Kickstart 2.04 (V37), ROM only | `PASS selftest`, 127 of 127, free memory equal; Choose Directory... ghosted |

Real mouse and keyboard on 3.2 under emulation: Tab; MakeDir typed into its
requester, the directory appearing in `RAM:`, selected with a click and
deleted through Delete and its requester; Panes > Choose Directory... picked
with the mouse, cancelled with Esc, and used to enter `C` (the pane then
showed `DH0:C`); a volume button; a double click into `Libs`; Info by button
and key; Settings > Show Icons? unchecked; Project > Quit Filer... asking.

From the Shell on 3.2: `LIST` with `SORT size` and with `PAT`, `COPY` of a
directory with `ALL QUIET` and of a file, `DELETE` of both with `ALL`, and
the failures (an object that is not there, a bad `SORT`, a missing argument,
an unknown command) with return codes 0, 10, 10, 20 and 5.

Miggy1200 (68020, AmigaOS 3.2.3), 2026-12-11 build: `--selftest` PASS,
return code 0.

## How it uses amiga-sys

Every system call goes through `amiga-sys`, nearly all through safe guards:

- GadTools windows, gadgets and menus: the window owns its gadget list, its
  menu strip and its AppWindow; `ClearMenuStrip`, `item_mut`, `set_checked`
  and `ResetMenuStrip` change a checkmark; `string_into` reads a path field.
- Text measured on a RastPort without a bitmap (`InitRastPort(None)`) in the
  screen's fonts (`Screen::font`, `Screen::rast_port_font`).
- Requesters: `EasyRequestArgs`, and `BuildEasyRequestArgs` with
  `SysReqHandler` for the test; ASL through `AslRequest` with `FileTag`s.
- DOS: locks, files, `Examine`/`ExNext`, `ExAllControl`, the DOS list
  (`LockDosList`, `DosEntry`), a `Notify` per pane, `ReadArgs`.
- Workbench and icons: an `AppPort` with `AddAppWindowA` and `AppMessage`s;
  tool types through `DiskObject::do_ToolTypes` and `set_do_ToolTypes`.

`unsafe` blocks before and after this round of new `amiga-sys` APIs:

| File | Before | After |
| --- | --- | --- |
| `src/sys.rs` | 19, and 2 `unsafe fn` | 4 |
| `src/gt.rs` | 1 | 0 |
| `src/gui.rs` | 1 | 0 |

| Remaining `unsafe` | Why `amiga-sys` has no safe form |
| --- | --- |
| `sys.rs` `Parsed::text`: a string `ReadArgs` stored | the result array holds untyped words; only the template says which are strings |
| `sys.rs` `Parsed::many`: the strings of a `/M` option | the same, for a NULL-terminated array |
| `sys.rs` `FakeDrop::send`: a zeroed `AppMessage` | the generated struct has no `Default` |
| `sys.rs` `FakeDrop::send`: `PutMsg` to the AppPort | the test impersonates Workbench, which no safe API allows |

## Limits

- Workbench was not running in any test, so no real icon drop and no start
  from Workbench were tried; the drop handler was fed a message made by the
  test.
- A click on the empty part of a list does not make its pane the active one:
  GadTools reports clicks on rows only. Use Tab, Panes > Other Pane, a row
  or the pane's path field.
- Directories are read with `ExAll` on dos.library V39 and V47 or later, and
  with `Examine`/`ExNext` on V37 and on V40 to V46 (3.1 to 3.9), where
  `amiga-sys` refuses `ExAll`. 3.1 to 3.9 were not tested.
- Every test ran on a 640 by 256 screen with 9-pixel fonts; 8-pixel and
  proportional fonts are covered only by the unit tests' made-up measures.
  With fonts too large for the screen the program says so and ends.
- A list uses a fixed-width font. On a 640-pixel screen a row shows name,
  size and date. On Kickstart 2.04 a list scrolls back to its top when the
  window is sized. At most eight volume buttons, made when the window opens.
- The window does not answer while an operation runs, except for Cancel in
  the progress window. Copy asks before replacing a file; there is no
  "replace all". Links get no special treatment; names longer than 107
  characters are refused.
- "Show Icons?" hides `.info` files from the lists only. If memory runs out
  inside the Rust allocator the program aborts, as any `std` program does.
