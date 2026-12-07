# filer

A two-pane directory utility for AmigaOS, in the tradition of the Amiga's
directory utilities, with a batch mode for the shell. It is written in Rust
with the Novus toolchain and talks to AmigaOS only through the `amiga-sys`
crate (the NDK 3.2 as typed Rust).

It is a Novus showcase: an ordinary `std` Rust program of about 2,950 lines
(150 of them unit tests, 380 the unattended test) that builds to a 324 KB
executable for a 68020 or better. It needs AmigaOS 2.04 (V37) and uses what
later versions add when it is there. So far it has run only under emulation,
and only through its unattended test: nobody has looked at the window yet.

## Run

```
filer                                   the two-pane window
filer COPY FROM/A,TO/A,ALL/S,QUIET/S    copy a file or, with ALL, a directory
filer LIST DIR,PAT/K,SORT/K             list a directory; SORT is name, size or date
filer DELETE FILE/M/A,ALL/S,FORCE/S     delete files, patterns and, with ALL, directories
filer --selftest                        test the program without a user
```

The window opens on the default public screen. Each pane has a path field, a
list of entries (name, size, date, and as far as the width allows protection
bits and comment) and a status line with the free space of its volume; the
line below the lists shows the entry clicked last in full. A click selects or
deselects an entry, a double click enters a directory or shows a file's
information. Commands work on the selected entries of the active pane, or on
the entry clicked last if none is selected, and Copy and Move go to the other
pane's directory.

| Button | Key | Does |
| --- | --- | --- |
| Copy, Move | `c`, `m` | to the other pane; directories with all they hold, with a progress window and Cancel |
| Rename | `n` | the first chosen entry |
| Delete | `d`, Del | after asking; directories with all they hold |
| MakeDir | `k` | in the active pane |
| Protect | `p` | `rwed` sets exactly those bits, `+s-d` changes the ones named |
| Comment | `o` | the file comment |
| Info | `i` | size, date, bits, comment, and the icon's default tool and tool types |
| Parent, Root | `a` or `/`, `r` | go up |
| Select | `s` | by AmigaDOS pattern, such as `#?.info` |
| Refresh | `f` | read both directories again |

Tab changes the active pane, `+` and `-` select all or nothing. The volume
buttons come from the DOS list. The menus repeat the commands with Amiga-key
shortcuts and add "Choose directory..." (the ASL requester), "About..." and
"Quit". Ctrl-C quits.

A pane follows its directory: when another program adds or removes a file,
the list is read again (`StartNotify`). An object's `.info` file is copied,
moved, renamed and deleted with it, and Workbench is told (`UpdateWorkbench`).
Copies keep date, protection bits and comment. Errors come as requesters with
AmigaDOS's own text for the error code.

Started from Workbench, filer reads the tool types of its icon: `LEFT` and
`TOP` place the window, `LEFTDIR` and `RIGHTDIR` name the start directories;
icons selected together with it are shown instead. The window is an
AppWindow: an icon dropped on a pane makes that pane show the drawer, or the
drawer the file is in.

The batch commands use the same engine. They return 0, 5 when stopped with
Ctrl-C, 10 when the operation failed and 20 for arguments that do not fit the
template.

## Build

For AmigaOS, with the Novus toolchain as the compiler and `AMIGA_NDK` set to
an NDK 3.2 directory:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/filer`.

On the development machine only the unit tests of the plain modules build:

```
cargo test --target aarch64-apple-darwin
```

## Layout

| File | Contents | `unsafe` blocks |
| --- | --- | --- |
| `src/text.rs` | Latin-1 text, paths, protection bits, requester text (unit-tested) | 0 |
| `src/entry.rs` | A directory entry, sort order, list row (unit-tested) | 0 |
| `src/layout.rs` | Commands, keys, gadget positions for a screen size (unit-tested) | 0 |
| `src/engine.rs` | Read, copy, move, rename, delete, protect, comment, info | 0 |
| `src/gui.rs` | The window: panes, commands, requesters, progress, events | 0 |
| `src/cli.rs` | `COPY`, `LIST`, `DELETE` and their `ReadArgs` templates | 0 |
| `src/selftest.rs` | The unattended test | 0 |
| `src/gt.rs` | GadTools window with gadgets, menus and AppWindow; requesters | 15 |
| `src/sys.rs` | The libraries; DOS list, `ExAll`, notification, AppMessages, icons, ASL | 16 |

## What it shows of the SDK

Each library is a handle (`amiga_sys::Dos`, `Intuition`, ...) and each vector
a method under its NDK name. 55 vectors are called through safe methods and
guards, 34 through `unsafe` methods. All 31 `unsafe` blocks are in `gt.rs`
and `sys.rs`, each with the reason it is sound; the other 2,100 lines are
safe Rust.

| Library | Safe methods and guards | `unsafe` methods |
| --- | --- | --- |
| dos | `Lock` `UnLock` `Examine` `ExNext` `Info` `Open` `Close` `Read` `Write` `CreateDir` `DeleteFile` `Rename` `SetComment` `SetProtection` `SetFileDate` `NameFromLock` `SameLock` `ParentDir` `ParsePatternNoCase` `MatchPatternNoCase` `ReadArgs` `FreeArgs` `Input` `FGetC` `UnGetC` `Fault` `DateToStr` `GetCurrentDirName` `CheckSignal` `IoErr` `Delay` `AllocDosObject` `FreeDosObject` | `ExAll` `LockDosList` `NextDosEntry` `UnLockDosList` `StartNotify` `EndNotify` |
| exec | `Wait` `SetSignal` `CreateMsgPort` `DeleteMsgPort` `GetMsg` `AvailMem` | `ReplyMsg` `PutMsg` |
| intuition | `LockPubScreen` `UnlockPubScreen` `OpenWindowTagList` `CloseWindow` `EasyRequestArgs` `DoubleClick` | `AddGList` `RefreshGList` `SetMenuStrip` `ClearMenuStrip` `ItemAddress` `BuildEasyRequestArgs` `SysReqHandler` `FreeSysRequest` |
| gadtools | none: the crate has no safe GadTools method | `GetVisualInfoA` `FreeVisualInfo` `CreateContext` `CreateGadgetA` `FreeGadgets` `GT_RefreshWindow` `GT_SetGadgetAttrsA` `GT_GetGadgetAttrsA` (V39) `GT_GetIMsg` `GT_ReplyIMsg` `GT_BeginRefresh` `GT_EndRefresh` `CreateMenusA` `LayoutMenusA` `FreeMenus` |
| icon | `GetDiskObject` `GetDefDiskObject` `PutDiskObject` `FindToolType` `FreeDiskObject` | none; reading and filling in a `DiskObject`'s fields is `unsafe` |
| workbench | `UpdateWorkbench` | `AddAppWindowA` `RemoveAppWindow` |
| asl | `AllocAslRequest` `FreeAslRequest` | `AslRequest` |
| utility | `Stricmp` `Amiga2Date` | |

How the safe side is used:

- Locks, files, `FileInfoBlock`s, parsed arguments, the public screen lock,
  windows and message ports are guards. The engine has no cleanup code: an
  error returns with `?` and nothing stays locked, which the test checks by
  deleting its whole tree at the end.
- `Form` in `gt.rs` is the same idea for GadTools: its `drop` removes the
  AppWindow, clears the menu strip, closes the window, then frees gadgets
  and menus, in the order the Autodocs ask for. The strings, lists and
  `TextAttr` the gadgets point to live in the `Form`.
- Versions: directories are read with `ExAll` from dos.library V39 and with
  `Examine`/`ExNext` on V37; a listview keeps its scroll position on V39
  (`gadtools.v39()`); icon, workbench and asl are optional.
- The batch mode takes its command word off the argument line with `FGetC`
  on `Input()` and then lets the safe `ReadArgs` parse the rest.

## Test

`filer --selftest` builds a tree in `RAM:` (nested directories, an empty
file, a 70,000-byte file, a file with comment, protection bits and a date in
1991, a file with an icon), opens the real window on it and works through
the program: 42 steps, run twice so that the free memory before and after
the second pass can be compared. Requesters are opened for real and answered
from a script; clicks, keys and menu picks are the events the window would
deliver. It covers selection by pattern, recursive copy compared byte for
byte with dates, bits and comments, a file made behind the window's back
appearing through notification, rename with icon, make directory, double
click, move, protect, comment, the Info window, Cancel and Ctrl-C during an
operation, a synthetic AppMessage, volume, Parent and Root, the three batch
commands, tool types, and the error paths: object in use, delete-protected,
directory not found, name too long, bad pattern, bad protection bits, a
directory copied into itself, both panes on one directory.

Results seen, all on an emulated A1200 or A3000 (68020), started from the
startup-sequence with no Workbench running:

| System | Result |
| --- | --- |
| AmigaOS 3.2 (Kickstart 47) with its disk libraries | `PASS selftest`, 85 of 85 checks, free memory equal before and after the second pass |
| Kickstart 3.0 (V39) from ROM only, no asl.library | `PASS selftest`, 85 of 85, free memory equal |
| Kickstart 2.04 (V37) from ROM only, no asl.library | `PASS selftest`, 85 of 85, free memory equal |

On 3.2 the batch commands were also run from the shell: `LIST` with `PAT`
and `SORT`, `COPY` of a file and of a directory with and without `ALL`,
`DELETE` with `ALL`, and the failures (object not found, missing argument,
bad `SORT`, unknown command) with return codes 0, 10, 20 and 5.

The unit tests of `text`, `entry` and `layout` pass on the development
machine (12 tests).

## Limits

- Not yet run with a user: the window's look, the waiting requesters, the
  ASL requester, a start from Workbench and a real icon drop are untested.
  Workbench was not running in the tests, so `AddAppWindowA` returned NULL
  there and the drop handler was fed a message made by the test.
- Gadgets use the 8-pixel ROM font whatever the screen's font is, and the
  window has a fixed size chosen for the screen when it opens. On a
  640-pixel screen a list row shows name, size and date; protection bits and
  comment are in the line below the lists.
- At most eight volume buttons, made when the window opens.
- The window does not answer while an operation runs, except for Cancel in
  the progress window.
- Copy replaces an existing file after asking; there is no "replace all".
- Links get no special treatment. Names longer than 107 characters
  are refused.
- Menus have the old look: `amiga-sys` has no typed tag for
  `WA_NewLookMenus`.
- If memory runs out inside the Rust allocator the program aborts, as any
  `std` program does.
