# Native display API: screens and windows

**Status:** API proposal. Names and examples below are design targets, not
implemented `amiga-display` APIs.

This is the foundation for the [Copper-first design](copper-api-design.md) and
the [SDK crate map](amiga-sdk-crate-map.md). It targets AmigaOS 2.04+ native
Intuition screens and windows. L3 `amiga` supplies ordinary application entry
points with no `unsafe`; L2 `amiga-display` owns all native state; L1
`amiga-sys` keeps exact NDK access. Shared ports, signals, messages, and
library ownership come from `amiga-exec`. A future RTG backend must be explicit
about which native chipset features it can support.

## Two screen relationships

| Path | L3 entry point | What application owns | Hardware control |
| --- | --- | --- | --- |
| Default public screen | `Window::new(title).open()` | Window. Intuition chooses current default public screen. | Window drawing and input only. |
| Named public screen | `Window::on_public(name, title).open()` | Window; Intuition holds its public-screen lock while window exists. Missing name is an error. | Window drawing and input only. |
| Private native screen | `Screen::native(width, height).depth(depth).open()` then `screen.window(title).open()` | Screen, its ViewPort/display state, and child windows. | Palette, Copper, bitplanes, sprites, and blitter under screen capability rules. |

No `Window::screen_fallback(true)`: it can silently change a public-screen
window into a privately owned display with different mode, palette, and
cleanup. Caller chooses public or private screen. Public-screen windows never
gain Copper or whole-screen palette mutation through a `Window` method.
Intuition's default public screen need not be Workbench. Its named-public
window path manages the screen lock itself; callers need `LockPubScreen` only
when they inspect a public screen before opening a window.

## L3 shape

These signatures show intended use, not a promise that each named method is
already present. Builders hold only configuration; `open()` performs native
allocation and library calls.

```rust
use amiga::display::{CopperProgram, Screen, Window, WindowEvent};

fn public_window() -> Result<(), amiga::AmigaError> {
    // Ordinary application: current default public screen.
    let mut window = Window::new("Palette tool")
        .inner_size(320, 160)
        .close_gadget(true)
        .open()?;

    window.canvas().line((8, 8), (120, 80));
    while let Some(event) = window.wait_event()? {
        if matches!(event, WindowEvent::CloseRequested) {
            break;
        }
    }
    Ok(())
}

fn native_window(program: CopperProgram) -> Result<(), amiga::AmigaError> {
    // Native effect: explicit private screen. Window borrows screen in user code.
    let screen = Screen::native(320, 200)
        .depth(1)
        .title("Copper bars")
        .open()?;
    let mut window = screen.window("Close to quit")
        .inner_size(270, 20)
        .close_gadget(true)
        .open()?;

    // Later Copper API updates same screen while window stays open.
    screen.copper().replace(program)?;
    while let Some(event) = window.wait_event()? {
        if matches!(event, WindowEvent::CloseRequested) {
            break;
        }
    }
    Ok(())
}
```

`Screen::native` deliberately requests native planar display, not an
unspecified “best graphics backend.” Optional `.mode(DisplayModeId)` pins an
NDK display ID; otherwise L2 chooses a valid native mode for requested size,
depth, overscan, and installed chipset. `.overscan(...)` and `.font(...)` are
setup options. `screen.size()`, `screen.depth()`, and `screen.mode()` report
what actually opened. Invalid combinations fail at `open()`; no hidden
resampling, bitmap conversion, or display rebuild. Native mode selection and
actual values need FS-UAE and hardware checks before this API ships.

Window dimensions default to **interior** pixels; drawing coordinates start
at its interior origin. `.outer_size(...)` is explicit for callers matching
NDK window geometry. `.fit_on_screen()` opts into Intuition auto-adjustment;
`window.inner_size()` and `window.outer_size()` report actual dimensions,
including after resize. `Window::on_public` never silently falls back to
another public screen. A separate explicit fallback option may be added if
applications need it.

Rust `&str` titles convert once at open or title update. Start with Latin-1;
NUL and unrepresentable characters return an error. L3 must
not silently replace characters. L2 retains title storage for as long as the
native API may reference it. Font selection likewise retains or copies
whatever native lifetime requires.

## Ownership contract

```text
Screen (L3)                 Window<'screen> (L3)
    |                             |
ScreenOwner (L2) <------ WindowOwner<'screen> (L2)
    |                             |
OpenScreenTagList       OpenWindowTagList
CloseScreen             CloseWindow
```

- `Screen` owns private screen and its ViewPort. `Window<'screen>` borrows it
  in ordinary Rust code; screen cannot be dropped while live window is used.
  `screen.copper()` takes `&self`, so window's shared borrow does not prevent
  effect updates. L2 serializes native screen changes on owning task.
- L2 also retains one shared native screen state behind each window. This is
  required because safe `mem::forget(window)` can end the Rust borrow without
  running `Drop`. In that case native window and screen may leak, but screen
  cannot close while forgotten window still points into it. Shared ownership
  costs setup-time allocation/reference counts, never a per-pixel operation.
- Public windows own their library guards and native window state; they do not
  pretend to own the public screen. An optional borrowed `PublicScreen` lock
  may support inspection, but it cannot be converted into a private `Screen`.
- Screen/window/canvas/event handles are task-affine (`!Send`, `!Sync`) until
  an operation has a proven transfer protocol. L2 holds native resources
  behind opaque handles. L3 exposes no safe raw pointer or `&mut` native
  structure that could invalidate this ownership.
- Private screens start private. Publishing one for other tasks requires a
  separate lifecycle API: foreign visitors can make `CloseScreen` fail.
  Before exposing publication, L2 needs fallible `try_close` semantics and a
  safe response to forgotten/foreign visitors. Ordinary private-screen
  cleanup closes windows before screen, then libraries.

## Window events and drawing

`Window::poll_event()` drains one queued event without waiting.
`Window::wait_event()` first checks queue, then waits on its signal plus
Ctrl-C; `None` means Ctrl-C for the blocking method and empty queue for the
nonblocking one. Messages are copied or guarded as required, replied exactly
once, and never read after reply. Supported classes are surfaced as typed
`WindowEvent` variants: close, key, mouse, resize, refresh, gadget/menu when
those options are enabled. Unknown classes carry class/code rather than being
silently discarded. L2's advanced message guard covers pointer-bearing NDK
fields that cannot safely become owned values.

Simple windows default to smart refresh with no sizing gadget and no care
refresh events. Programs that enable resizing or request redraw events use a
`Refresh` event guard:

```rust
match window.wait_event()? {
    Some(WindowEvent::Refresh(refresh)) => {
        refresh.redraw(|canvas| draw_scene(canvas, &scene));
    }
    Some(WindowEvent::CloseRequested) | None => return Ok(()),
    _ => {}
}
```

`Refresh::redraw` pairs `BeginRefresh`/`EndRefresh` and replies to its
IntuiMessage. Dropping an unused refresh guard performs the minimum required
pair and reply; unwinding during redraw still ends an active refresh. L2
tracks a pending guard so even `mem::forget(refresh)`
cannot let window close with an outstanding message. A `Canvas<'window>`
borrows window for direct RastPort drawing and uses native layer clipping;
`RefreshCanvas` only exists inside the refresh pair. GadTools-backed windows
must use their matching `GT_BeginRefresh`/`GT_EndRefresh` protocol rather than
the plain Intuition pair. L2 must not call blocking DOS or unrelated Intuition
operations while a refresh layer is locked.

Drawing methods use pens and native RastPort operations. They do not allocate
a software framebuffer or convert to chunky pixels. `window.canvas()` needs
no separate `Graphics` argument: L2 retains required library guard. Existing
`Canvas` line/rect/text methods can migrate without changing their coordinate
meaning. A separate screen bitmap API later gives blitter and Copper access
to Chip RAM without changing window RastPort semantics.

## Layer call map

| User operation | L3 | L2 `amiga-display` responsibility | L1 `amiga-sys` path |
| --- | --- | --- | --- |
| Open private screen | `Screen::native(...).open()` | Resolve native mode, check OS/chipset, retain title/font and libraries, own screen and ViewPort | `OpenLibrary`, graphics mode queries, `OpenScreenTagList` |
| Open child window | `screen.window(...).open()` | Retain screen state, validate geometry/IDCMP flags, own window/port | `OpenWindowTagList` with `WA_CustomScreen` |
| Open public window | `Window::new(...)` or `Window::on_public(...)` | Use default/named public screen, retain window and library guard | `OpenWindowTagList`, optional `WA_PubScreenName` |
| Poll or wait | `window.poll_event()` / `wait_event()` | Drain first, copy/guard message, reply once, combine signal wait | `GetMsg`, `Wait`, `ReplyMsg` |
| Draw or refresh | `window.canvas()` / refresh guard | Hold window and graphics guard; pair refresh calls | RastPort graphics calls, `BeginRefresh`, `EndRefresh` |
| Close | `Drop` (later `try_close` for published screens) | Drain/retire events, close window before screen; keep forgotten children safe | `CloseWindow`, `CloseScreen`, `CloseLibrary` |

For Copper, `screen.viewport()` will expose a borrowed, opaque ViewPort handle
and `screen.copper()` a screen-scoped controller. For bitmaps, blitter, and
sprites, all resource handles will use the same screen identity and Chip DMA
ownership rules. A public window never implies permission to alter the public
screen's ViewPort. No new crate split is needed to add these surfaces.

## Migration and acceptance

Current `amiga` has `Exec`, `Graphics`, `Intuition`, `WindowBuilder`, `Window`,
`Canvas`, and a limited `Event` enum. Migrate native ownership and unsafe
calls into L2 without dropping existing user workflows abruptly. Keep old
entry points as deprecated forwarding adapters until callers and examples
move; then enforce L3 `#![forbid(unsafe_code)]`. Direct raw access moves to
`amiga-sys`/unsafe L2 rather than staying in L3.

First native acceptance: one default-public window, one explicit private
screen with a child window, event queue with two messages before `Wait`,
refresh/resize, failed-open rollback, normal close order, and forgotten child
handle. Run under FS-UAE and on Miggy1200 where screen mode, palette, timing,
or resource cleanup is hardware-sensitive. Measure setup allocations and
window drawing against current wrapper/raw C before claiming low overhead.

Native behavior references: [public screens](https://wiki.amigaos.net/wiki/Public_Screen_Type),
[window tags and geometry](https://wiki.amigaos.net/wiki/Window_Structures_and_Functions),
[refresh protocol](https://wiki.amigaos.net/wiki/Window_Display_Preservation),
[IDCMP and message ownership](https://wiki.amigaos.net/wiki/Intuition_Input_and_Output_Methods).
