# filer

A two-pane directory utility for AmigaOS, in the tradition of the Amiga's
directory utilities, with a batch mode for the shell. It is written in Rust
with the Novus toolchain and talks to AmigaOS only through the `amiga-sys`
crate (the NDK 3.2 as typed Rust).

It is a Novus showcase: an ordinary `std` Rust program of about 3,640 lines
(270 of them unit tests, 510 the unattended test) that builds to a 368 KB
executable for a 68020 or better. Its windows are laid out by the
`amiga-layout` crate. It needs AmigaOS 2.04 (V37) and uses what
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

The window opens on the default public screen, as large as the screen
allows, and can be sized down to the smallest size its gadgets fit in. Each
pane has a path field, a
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

The window is laid out for the screen's fonts, whatever they are. Buttons,
text lines and path fields use the screen's font; the lists, whose rows are
columns of characters, use the fixed-width font the screen gives its
windows. The two panes share the window's width equally and their lists
take the height that is left, a whole row at a time, so the status line
sits right under the last row; path field and status line follow their
pane. The volume buttons are the first of eight equal places, with as much
of each volume's name as its button has room for, and the command buttons
are two rows of six equal places. A status line reads "3 of 31 selected,
5120K free" where there is room and "3 of 31, 5120K free" where there is
not, and the line below the lists is cut with a `~` rather than clipped.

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
| `src/layout.rs` | Commands, keys, the layout tree of each window with measured leaves (unit-tested) | 0 |
| `src/engine.rs` | Read, copy, move, rename, delete, protect, comment, info | 0 |
| `src/gui.rs` | The window: panes, commands, requesters, progress, events | 0 |
| `src/cli.rs` | `COPY`, `LIST`, `DELETE` and their `ReadArgs` templates | 0 |
| `src/selftest.rs` | The unattended test | 0 |
| `src/gt.rs` | The fonts; GadTools window with gadgets placed by a layout tree and made again for each new size, menus and AppWindow; requesters | 19 |
| `src/sys.rs` | The libraries; DOS list, `ExAll`, notification, AppMessages, icons, ASL | 16 |

## What it shows of the SDK

Each library is a handle (`amiga_sys::Dos`, `Intuition`, ...) and each vector
a method under its NDK name. 67 vectors are called through safe methods and
guards, 35 through `unsafe` methods. All 35 `unsafe` blocks are in `gt.rs`
and `sys.rs`, each with the reason it is sound; the other 2,530 lines are
safe Rust.

| Library | Safe methods and guards | `unsafe` methods |
| --- | --- | --- |
| dos | `Lock` `UnLock` `Examine` `ExNext` `Info` `Open` `Close` `Read` `Write` `CreateDir` `DeleteFile` `Rename` `SetComment` `SetProtection` `SetFileDate` `NameFromLock` `SameLock` `ParentDir` `ParsePatternNoCase` `MatchPatternNoCase` `ReadArgs` `FreeArgs` `Input` `FGetC` `UnGetC` `Fault` `DateToStr` `GetCurrentDirName` `CheckSignal` `IoErr` `Delay` `AllocDosObject` `FreeDosObject` | `ExAll` `LockDosList` `NextDosEntry` `UnLockDosList` `StartNotify` `EndNotify` |
| exec | `Wait` `SetSignal` `CreateMsgPort` `DeleteMsgPort` `GetMsg` `AvailMem` | `ReplyMsg` `PutMsg` |
| intuition | `LockPubScreen` `UnlockPubScreen` `OpenWindowTagList` `CloseWindow` `WindowLimits` `RefreshWindowFrame` `ChangeWindowBox` `SizeWindow` (both in the test) `EasyRequestArgs` `DoubleClick` | `AddGList` `RemoveGList` `RefreshGList` `SetMenuStrip` `ClearMenuStrip` `ItemAddress` `BuildEasyRequestArgs` `SysReqHandler` `FreeSysRequest` |
| graphics | `OpenFont` `CloseFont` `FontExtent` `InitBitMap` `InitRastPort` `SetFont` `TextLength` `EraseRect` | none; reading the screen's fonts and borrowing the window's RastPort is `unsafe` |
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
  and menus, in the order the Autodocs ask for. The strings and lists the
  gadgets point to live in the `Form`.
- Layout: `layout.rs` builds one `amiga-layout` tree of rows and columns for
  each window. Every leaf is as large as its text measures (`TextLength` in
  the font the gadget is drawn with, plus the frame GadTools draws around
  it), so nothing assumes an 8-pixel font. A list grows in steps of a row
  (`.step`), the banks of buttons are `equal()` rows, and the tests ask
  the tree for its leaves' smallest sizes (`leaves`) and compare its
  rectangles with `contains` and `intersects`. The tree's `min()` plus the
  borders is the window's `WindowLimits` minimum, set once the window is
  open and its borders are known. On `IDCMP_NEWSIZE` the `Form` places the
  tree in the new inner area and does what the GadTools Autodocs ask for:
  `RemoveGList`, `FreeGadgets`, `EraseRect`, `RefreshWindowFrame`,
  `CreateGadgetA` for each leaf's new rectangle, `AddGList`,
  `RefreshGList`, `GT_RefreshWindow`. Each gadget comes back with what it
  showed: a path that was typed, the rows of a list and (from V39) where it
  was scrolled to, the text of a line.
- Versions: directories are read with `ExAll` from dos.library V39 and with
  `Examine`/`ExNext` on V37; a listview keeps its scroll position on V39
  (`gadtools.v39()`); icon, workbench and asl are optional.
- The batch mode takes its command word off the argument line with `FGetC`
  on `Input()` and then lets the safe `ReadArgs` parse the rest.

## Test

`filer --selftest` builds a tree in `RAM:` (nested directories, an empty
file, a 70,000-byte file, a file with comment, protection bits and a date in
1991, a file with an icon), opens the real window on it and works through
the program: 50 steps, run twice so that the free memory before and after
the second pass can be compared. Requesters are opened for real and answered
from a script; clicks, keys and menu picks are the events the window would
deliver. Eight of the steps are about the window's size: the window is
sized to its minimum with `ChangeWindowBox` and every gadget must be inside
the borders, apart from all others, no smaller than its measured minimum,
wide enough for its text, and the GadTools gadget must have exactly the box
the layout gave it (a string gadget: centred in it); the widest status line must fit; the window grows by a list
row with `SizeWindow` and to the whole screen and shrinks again, and the
panes must share the width, the lists take the height, and a typed path, the
list's rows and its scroll position survive; a size below the minimum must
be refused; four more rounds of growing and shrinking follow, so each pass
makes the gadgets 13 times before the memory is compared. It also covers
selection by pattern, recursive copy compared byte for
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
| AmigaOS 3.2 (Kickstart 47) with its disk libraries | `PASS selftest`, 101 of 101 checks, free memory equal before and after the second pass |
| Kickstart 3.0 (V39) from ROM only, no asl.library | `PASS selftest`, 101 of 101, free memory equal |
| Kickstart 2.04 (V37) from ROM only, no asl.library | `PASS selftest`, 101 of 101, free memory equal; GadTools V37 cannot say where a list is scrolled to, so that part of one check is skipped |

On all three the screen was 640 by 256 with a font 9 pixels high and 10
wide for both text and lists: the window opened at 636 by 244 and its
smallest size was 594 by 151. No run had an 8-pixel or a proportional font;
those are covered only by the unit tests, with made-up font measures. That
a text line shows a text whole exactly when the text is no wider than the
line less 8 pixels was checked once on V37 and V47 by reading the window's
pixels; that check is not part of the test.

On 3.2 the batch commands were also run from the shell: `LIST` with `PAT`
and `SORT`, `COPY` of a file and of a directory with and without `ALL`,
`DELETE` with `ALL`, and the failures (object not found, missing argument,
bad `SORT`, unknown command) with return codes 0, 10, 20 and 5.

The unit tests of `text`, `entry` and `layout` pass on the development
machine (16 tests). Those of `layout` place the trees with two made-up
fonts, at the minimum size and larger.

## Limits

- Not yet run with a user: the window's look, the waiting requesters, the
  ASL requester, a start from Workbench and a real icon drop are untested.
  Workbench was not running in the tests, so `AddAppWindowA` returned NULL
  there and the drop handler was fed a message made by the test.
- With fonts so large that the smallest layout is larger than the screen,
  the program says so and ends. The lists grow by whole rows, so up to a
  row of empty space is left below the status lines. On a 640-pixel
  screen a list row shows name, size and date; protection bits and comment
  are in the line below the lists.
- A list's rows are columns of characters, so a list uses a fixed-width
  font: the one the screen gives its windows, or the ROM font if that one
  is proportional.
- On Kickstart 2.04 a list starts at its top again when the window is sized.
- The requesters have a fixed size.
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
