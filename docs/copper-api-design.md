# Copper-first L2/L3 display API design

**Status:** proposal for review; code examples show proposed APIs, not current
`amiga` source.

## Contract

L3 `amiga` is the safe application API for the whole machine, not a graphics-only
facade. Screen, window, Copper, blitter, sprite, animation, sound, and other APIs
must share names, resource types, errors, and lifecycle rules. L3 source must
eventually use `#![forbid(unsafe_code)]`. L2 owns the FFI, hardware state,
validation, and cleanup; L1 `amiga-sys` remains the faithful raw NDK path.

Make Amiga concepts easier to use without disguising them as modern graphics
APIs. Preserve ViewPorts, RastPorts, planar bitmaps, pens, Copper beam timing,
blitter operations, and hardware sprites where those distinctions affect what
the machine does. L3 may remove boilerplate; it must not silently allocate,
copy, convert, emulate, or rebuild a display on a hot path. Make cost visible
in API names and documentation, and measure native code size and frame time.

Copper effects belong to a **screen ViewPort**, not an individual window. A
window opened on a private native screen can use that screen's Copper program;
an ordinary window on a shared public or RTG screen must not silently alter
other applications' display. AmigaOS merges user Copper instructions into its
ViewPort list and provides screen-level rebuild calls. [AmigaOS user Copper
lists](https://wiki.amigaos.net/wiki/Classic_Graphics_Primitives#User_Copper_Lists),
[Intuition screen updates](https://wiki.amigaos.net/wiki/Classic_Intuition_Screens).
The [OCS/ECS/AGA inventory](chipset-differences.md) defines mode and register
capability checks for this program; chipset labels alone are insufficient.

## Shared L3 vocabulary

| Type | Meaning across subsystems |
| --- | --- |
| `Screen` | Owned native screen, mode, ViewPort, and bitplanes. Owns installed effects; child handles retain its native state. |
| `Window<'screen>` | Intuition window with input and clipped RastPort drawing. `screen.window(...)` borrows that screen; public-screen windows retain their current path. |
| `ChipBitMap` | Native planar bitmap allocated in Chip RAM at creation. Screen bitplanes, blitter, and Copper can use compatible instances without a hidden copy. |
| `Sprite` | Owned native sprite data and hardware slot reservation; Copper can schedule position or data changes through this handle. |
| `Rgb4`, `Rgb8`, `Point`, `Rect`, `Beam` | Shared values. Color precision follows chipset capability; screen-relative lines and raw beam positions have distinct constructors. |
| `CopperProgram` | Ordered commands and retained resource handles. Construction is inert; installation validates mode and resource use. |

These are application concepts, not a demand for one L2 crate per type. Start
with one L2 native-display subsystem backed by `amiga-exec`; split it only if
dependency or size evidence warrants it. Screen/window ownership now in
`amiga/src/lib.rs` must move to L2 before L3 can forbid unsafe code.
The [screen/window foundation](display-screen-window-api.md) specifies the
public/private screen split, window ownership, events, and refresh behavior.

## Worked call map: `UserCopperExample.c`

The C example opens two libraries, creates a private screen and window, builds
32 COLOR00 changes, attaches a user list to the window's ViewPort, waits for
input, then frees resources. Proposed mapping:

| C operation | L3 application call | L2 responsibility | L1 NDK entry |
| --- | --- | --- | --- |
| `OpenLibrary` for Graphics and Intuition | `Screen::native(...).open()?` | Own both library guards and minimum-version checks. | `OpenLibrary`, `CloseLibrary` |
| `OpenScreenTags` with title, overscan, font | Screen builder options | Own screen, font reference, mode, and ViewPort. | `OpenScreenTagList`, `CloseScreen` |
| `OpenWindowTags` on custom screen | `screen.window(...).open()?` | Retain screen state; own window and IDCMP port. | `OpenWindowTagList`, `CloseWindow` |
| `AllocMem` and `CINIT` | `CopperProgram::new()` remains inert | Allocate cleared public `UCopList` and initialize intermediate storage only at install. | `AllocMem`, `UCopperListInit` |
| Loop of `CWAIT` and `CMOVE` | `program.at_line(line).color(0, rgb4)` | Validate ViewPort-relative line, pen, and color; append each wait and register move. | `CWait`, `CMove`, `CBump` |
| `CEND` | Implicit | Append required terminal wait and account for its storage. | `CWait`, `CBump` |
| `ViewPortAddress`, `Forbid`, pointer write, `Permit` | `screen.copper().replace(program)?` | Attach prepared list in a short, non-panicking critical section; preserve previous list for rollback. | `ViewPortAddress`, `Forbid`, `Permit` |
| `VideoControl` and `RethinkDisplay` | Same `replace` call | Enable ViewPort clipping, rebuild display, report failure, and roll back safely. | `VideoControl`, `RethinkDisplay` |
| `Wait`, `GetMsg`, `ReplyMsg` | `window.wait_event()?` | Drain queued IDCMP messages before sleeping; reply exactly once. | `Wait`, `GetMsg`, `ReplyMsg` |
| `FreeVPortCopLists`, `RemakeDisplay`, closes | Drop window, screen, installed program | Detach and retire list, then close window before screen and libraries; choose one list-freeing path. | `FreeVPortCopLists`, `RemakeDisplay`, `CloseWindow`, `CloseScreen`, `CloseLibrary` |

L1 must stay faithful to C's NDK capabilities. Current generated bindings
contain `UCopperListInit`, `CWait`, `CMove`, and `CBump`; they do not expose the
`CINIT/CWAIT/CMOVE/CEND` C macros as Rust names. Their macro semantics need
faithful L1 equivalents for raw users. L2 can call underlying functions and
hide pointer arithmetic, `CBump`, termination, and cleanup from L3. In the
OS-managed user-list format, `CEND` expands to `CWait(c, 10000, 255)` followed
by `CBump`; that is distinct from a raw hardware-list end word pair.
[CEND Autodoc](https://developer.amigaos3.net/autodocs/graphics.library/CEND.html).

The example also passes `NUMCOLORS` (32) to `CINIT` but emits 32 waits, 32
moves, and a terminating wait: **65 instructions**. NDK Autodocs describe the
initializer count as instruction capacity and say `CWait`/`CMove` report a full
list, with return codes unreliable before V47. L2 must count before allocation
and test the resulting display instead of inheriting this capacity mistake or
trusting old return values. This is exactly the sort of sharp edge L3 should
remove. [UCopperListInit](https://developer.amigaos3.net/autodocs/graphics.library/UCopperListInit.html),
[CWait](https://developer.amigaos3.net/autodocs/graphics.library/CWAIT.html),
[CMove](https://developer.amigaos3.net/autodocs/graphics.library/CMOVE.html).

One bar crosses layers as follows:

```text
L3  program.at_line(y).color(0, Rgb4::from_word(rgb))
     ↓
L2  Wait { viewport_line: y } + ColorMove { pen: 0, rgb4: rgb }
     ↓ compile after validating Screen mode and resource ownership
L1  CWait(base, ucl, y, 0); CBump(base, ucl);
    CMove(base, ucl, COLOR00 register address, rgb); CBump(base, ucl)
```

`Rgb4` remains a 12-bit native color; `COLOR00` register address exists only
inside L2/L1. L2 checks each allocation and NDK result, cleans partial setup,
and cannot leave a ViewPort pointing at freed memory. `Forbid`/`Permit` only
surround pointer attachment: no allocation, wait, or fallible OS call inside
that section. List removal and screen close require one tested ownership path;
the C sample's explicit `FreeVPortCopLists` plus later `CloseScreen` must not
be copied blindly into two independent Rust destructors.

Boundary rule for every subsystem: L3 builds domain operations and owns safe
handles; L2 checks invariants, retains native resources, and exposes safe
operations; L1 supplies raw ABI calls. L2 never depends on L3, and L3 never
needs an `unsafe` block to use an L2 safe operation. Current `amiga::sys`,
`raw()` accessors, and unsafe `version_cookie!` expansion need a separate
compatibility/migration audit before enforcing L3 `#![forbid(unsafe_code)]`.

### Minimum L2 surface

| L2 type or operation | Contract exposed upward |
| --- | --- |
| `ScreenOwner` / `WindowOwner` | Safe, task-affine ownership of native screen, ViewPort, window, and libraries. Windows retain their screen state. |
| `CopperPlan` | Pure ordered commands with typed register values and owned resource handles; no native pointer escapes. |
| `prepare_copper(&ScreenOwner, CopperPlan)` | Validate chipset, ViewPort-relative coordinates, instruction count, register access, and resource lifetimes; return an owned, inactive list bound to that screen or an error. |
| `ScreenOwner::replace_copper(prepared)` | Check screen identity; attach, clip, rebuild, and retire previous list as one recoverable state change. No displayed list points into freed storage, including when a handle is forgotten. |
| `RawCopperList` | Explicit unsafe L2 construction/install path for unchecked exact words; L3's safe raw-word constructor accepts only lists L2 can validate. |

## Ownership and borrowing

Keep Rust's normal ownership rules visible at L3. Opening a screen returns an
owned `Screen`; opening a window from it returns `Window<'screen>`. Its borrow
of the screen prevents ordinary code from dropping that screen while the
window is in use. `CopperProgram` is an owned value moved into `replace`;
replacing or removing it returns or retires the previous program through L2.
Commands that name a `Sprite` or `ChipBitMap` retain an owned internal handle on
installation, so the caller can drop its handle without freeing DMA data.
Use shared native ownership only where hardware or OS lifetimes require it;
do not force application code into `Rc<RefCell<_>>` for every resource.

Hardware also acts outside Rust's borrow checker. A live Copper program,
sprite, or blitter job may read Chip RAM after its setup call returns. CPU
access to a DMA-visible bitmap therefore goes through an exclusive mapping
guard or an operation that checks current DMA use at the access boundary. A
submitted blit retains its buffers and records its pending state until hardware
completion. Mutating or freeing a buffer while DMA may use it waits, returns an
error, or uses a separate buffer, according to the operation's documented cost.
No L3 method returns an unrestricted `&mut [u8]` into storage that hardware
can still read.

`Drop` is cleanup, not the sole safety proof: safe Rust can call
`mem::forget(window)` or `mem::forget(blit_job)`. L2 must retain native screen
state for forgotten windows, retain DMA buffers for forgotten jobs, and keep
pending-use checks effective even after a guard is forgotten. Such a call may
leak resources or make a later operation fail, but must not cause use-after-free
or conflicting mutable access. Screen/window handles remain task-affine; only
explicitly transferable data may cross tasks.

The compiler can enforce ownership, ordinary borrows, and typed register
values. Actual beam position, display mode, Chip RAM placement, OS ownership,
and DMA completion require L2 runtime validation. Both parts are necessary
for a safe L3 API.

L3 may re-export already ergonomic L2 value types. Wrap an L2 handle only when
that removes application boilerplate; do not maintain a second copy of screen
or Copper ownership in L3. `Screen::native(...).open()` delegates to
`ScreenOwner::open`, and `screen.copper().replace(program)` delegates to L2
prepare/replace. That makes L3 `#![forbid(unsafe_code)]` a mechanical gate,
not a promise that depends on undocumented caller obligations.

## L3 shape

Static bars on a private native screen should need no library bases, raw
registers, Chip RAM allocator, or unsafe block:

```rust
use amiga::display::{CopperProgram, Rgb4, Screen, WindowEvent};

const SPECTRUM: [u16; 32] = [
    0x604, 0x605, 0x606, 0x607, 0x617, 0x618, 0x619, 0x629,
    0x72a, 0x73b, 0x74b, 0x74c, 0x75d, 0x76e, 0x77e, 0x88f,
    0x7af, 0x6cf, 0x5ff, 0x4fb, 0x4f7, 0x3f3, 0x7f2, 0xbf1,
    0xff0, 0xfc0, 0xea0, 0xe80, 0xe60, 0xd40, 0xd20, 0xd00,
];

fn main() -> Result<(), amiga::AmigaError> {
    let screen = Screen::native(320, 200).depth(1).open()?;
    let mut window = screen.window("Copper bars").close_gadget(true).open()?;

    let mut copper = CopperProgram::new();
    let lines_per_color = screen.height() / SPECTRUM.len() as u16;
    for (i, color) in SPECTRUM.iter().copied().enumerate() {
        let line = i as u16 * lines_per_color;
        copper.at_line(line).color(0, Rgb4::try_from_word(color)?);
    }
    screen.copper().replace(copper)?;

    while let Some(event) = window.wait_event()? {
        if matches!(event, WindowEvent::CloseRequested) { break; }
    }
    Ok(())
}
```

This uses the C example's full spectrum. Screen font, overscan, window geometry,
and inactive-window flags remain explicit builder choices when wanted; normal
defaults need no tag arrays.

`screen.copper().replace(...)` takes `&self`, so an open window does not block
an effect update through a long Rust borrow. L2 serializes updates on the
owning task and retains the screen while windows exist. Dropping or replacing
an installed program detaches it before releasing any DMA-visible resource.

For developers who need exact sequencing, expose the Copper's primitives in
the same L3 module: `wait(Beam)`, typed `set(register, value)`, `skip(Beam)`,
and a blitter-finished wait. Preserve instruction order. Named typed registers
cover supported custom-chip operations; pointer-bearing commands instead take
owned `ChipBitMap`/`Sprite`/blit handles, never an arbitrary address. Examples:

```rust
let mut program = CopperProgram::new();
program.wait(Beam::screen_line(80));
program.set(reg::COLOR[0], Rgb4::RED);
program.set(reg::BPLCON1, FineScroll::pixels(3));
program.at_line(120).sprite_position(&sprite, Point::new(100, 80));
screen.copper().replace(program)?;
```

A command accepting `&Sprite` retains an owned internal handle, not a borrowed
pointer that can outlive `sprite` accidentally.

A compatible `ChipBitMap` can supply screen bitplanes, blitter input, and
Copper bitplane changes without conversion. Window drawing still follows its
RastPort and clipping rules; sprites keep their native data format. Any
conversion helper must state when it allocates or copies, and should run once
at setup rather than every frame. L2 tracks outstanding DMA use; a safe call
cannot free or mutably alias storage still in use.

Cost contract: push known register, list-order, resource-type, and chipset
rules into Rust types, constant evaluation, and compiler diagnostics. Validate
remaining mode, allocation, and ownership facts when a screen, bitmap, sprite,
or Copper program is created or installed. Compile validated Copper programs
to native instructions; do not revalidate per scanline or per frame. Screen
opening and Chip RAM allocation happen at setup. Copper replacement is a
display update, not a cheap per-frame setter. Window drawing uses its RastPort
and OS clipping. Blitter calls remain asynchronous; pay for a completion
barrier before conflicting CPU access, reuse, or free, not after every blit.
No hidden allocation, copy, lock, or repeated chipset query in hot paths.
Conversion helpers state their cost and run at explicit steps. Measure code
size, Chip RAM use, and frame time against equivalent C/raw Rust on a 68020
baseline and Miggy1200.

| Rule or fact | Enforcement point |
| --- | --- |
| Constant register values, static Copper order, known chipset restrictions | Rust types, constant evaluation, compiler diagnostics. |
| Buffer ownership, ordinary borrows, task-affine handles | Rust types and borrow checker. |
| Actual mode, OS version, dynamic raw words, Chip RAM allocation result | L2 construction or install, once per change. |
| Outstanding DMA before conflicting CPU access or free | L2 access or ownership transition. |

Compiler warnings never substitute for a required L2 safety check when a value
or hardware state is only known at runtime.

## L2 responsibilities

- Own `graphics.library`/`intuition.library`, private screen, ViewPort, user
  Copper list, windows, chip buffers, sprite slots, and blitter access. Keep
  task-affine handles off other tasks.
- Compile L3 commands against actual chipset, display mode, palette depth,
  beam range, and OS version. Reject unsupported precision or require an
  explicit conversion at setup; do not silently substitute CPU drawing for
  requested Copper.
- Check command order, register values, pointer bounds, DMA memory placement,
  and lifetime dependencies. Build complete replacement before changing live
  display. Restore previous display state and release resources in safe order.
- Coordinate CPU drawing, blitter jobs, Copper reads, and sprite DMA. Graphics
  calls may return before the blitter finishes; L2 must wait before exposing
  affected memory for conflicting access or freeing it. [AmigaOS blitter
  guidance](https://wiki.amigaos.net/wiki/Graphics_Primitives).
- Handle OS-managed user lists separately from any full-display backend. OS
  documentation describes `CWAIT`/`CMOVE` for user lists and notes that
  `RethinkDisplay()` rebuilds the display and can take milliseconds. Live-update
  strategy needs native measurement before an
  animation API promises frame-rate changes. [User Copper lists](https://wiki.amigaos.net/wiki/Classic_Graphics_Primitives#User_Copper_Lists),
  [screen rebuild cost](https://wiki.amigaos.net/wiki/Classic_Intuition_Screens).

## Exact lists and diagnostics

L3 should accept raw instruction words through a fallible parser and installer
that validate hardware effects and resource references. Accepted words retain
their order and value. Unsupported or unprovable raw operations return a clear
error; unrestricted unchecked words remain an explicit L1/L2 unsafe escape
hatch. Hiding an unchecked install inside L2 would not make an L3 call safe.

Static explicit lists should get a Novus compiler warning for suspicious
ordering, including `WAIT 100` followed by `WAIT 50`: the second wait normally
completes immediately, even though the sequence is hardware-legal. Dynamic
lists receive the same analysis when installed. Masks, horizontal positions,
SKIP, and vertical wrap must be considered before warning. [Copper WAIT
semantics](https://www.ikod.se/wp-content/uploads/2020/08/Amiga_Hardware_Reference_Manual_3rd_Edition.pdf#page=41).

This assistance is for L1 and L2 users too. A compiler lint should inspect
statically visible `amiga-sys` calls, constant custom-register writes, and raw
Copper words as well as typed L2/L3 builders. It should warn, with location and
chipset assumptions, when known code likely:

- waits for an earlier beam position after a later one;
- starts a blit, then reads, writes, reuses, or frees the same known buffer
  before a completion barrier; or
- gives sprite DMA or a raw hardware Copper list storage known to be outside
  Chip RAM.

These examples follow [graphics blitter completion guidance](https://wiki.amigaos.net/wiki/Graphics_Primitives),
[hardware sprite data placement](https://wiki.amigaos.net/wiki/Hardware_Sprites),
and [Exec memory requirements](https://developer.amigaos3.net/autodocs/exec.library/AllocMem.html).
L1 remains a faithful raw NDK surface. Its `unsafe` calls do not disable
diagnostics, but dynamic pointers and hand-written assembly may be opaque.
Never claim complete proof from a partial list or unknown alias; issue a
warning only when the pattern is sufficiently clear. Hard errors require a
provably invalid use under the selected chipset/OS profile, and raw users
retain an explicit way to acknowledge intentional tricks. L2 checks hardware
state when resources or ownership change and owns lifetimes for safe operations;
it does not validate each Copper instruction while the beam runs. Share
versioned hardware rules between lint logic and L2 validation so they do not
disagree about register semantics or supported chipsets.

## First implementation slice

1. Move screen/window and shared display ownership into L2; expose an owned
   native `Screen` beside the existing public-screen `Window` path.
2. Install a static, safe COLOR-register program through an Intuition screen
   ViewPort. Run the C example's full 32-color spectrum through both C and
   Rust paths; check first/last bars, close, replacement, and failure cleanup
   in FS-UAE and on Miggy1200.
3. Add typed waits, register commands, non-DMA raw-word validation, and
   compiler diagnostics. Test rejected programs as well as accepted ones.
4. Add native `ChipBitMap`/`Sprite`/blitter handles and validate interoperation,
   DMA lifetime, timing, and unsupported display modes on real hardware.

Open design work: exact L3 register-value types; whether SKIP can be supported
through the OS-managed ViewPort path; safe blitter scheduling from a repeating
Copper list under AmigaOS multitasking; and a live-update method that avoids a
full display rebuild on every frame. None should be promised as implemented
until measured and tested.
