# Amiga-specific SDK crate map

**Status:** proposed boundaries, not an implementation or coverage claim.

Novus has three **API layers**, not three crates per feature. Keep raw NDK
bindings in one L1 crate, place native ownership and behavior in focused L2
crates, and expose common application workflows through modules of one L3
`amiga` crate. A small or specialist safe L2 API can be used directly; a pure
Amiga file format needs no invented L1 call or L3 wrapper.

```text
app -> amiga (L3) -> L2 subsystem -> amiga-exec (L2) -> amiga-sys (L1)
       \---------------- safe L2 direct ----------------/
```

L3 source must reach `#![forbid(unsafe_code)]`. L2 owns FFI, native resources,
task affinity, DMA lifetimes, validation, and cleanup. L1 preserves the raw NDK
and explicit caller obligations. All layers may be mixed in an application,
but raw access must document when it invalidates safe handles.

## Shared foundation

| Crate | State | Scope | L3 path |
| --- | --- | --- | --- |
| `amiga-sys` | Exists; expand | All raw NDK libraries, devices, structures, tags, vectors, custom-chip registers, and faithful Copper macro equivalents. One L1 crate with modules, not one crate per NDK library. | Direct L1 use for exact NDK and raw hardware control. |
| **New `amiga-exec`** | Planned foundation | Canonical L2 Exec ownership: libraries, Chip/Fast memory, tasks, signals, message ports, messages, devices/I/O, semaphores, timers, interrupt and cache primitives. [API contract](exec-api-design.md). | `amiga::exec`, `amiga::memory`, shared event operations; safe L2 use directly. |
| `amiga-core` | Exists; migrate | Temporary compatibility re-exports while Exec ownership moves to `amiga-exec` and DOS concerns move to `amiga-dos`. No competing native port, signal, or library owner. | Existing imports continue during migration. |
| `amiga` | Exists; refactor | One L3 facade with shared types, errors, builders, and cross-subsystem composition. Thin modules; no duplicate native ownership. | Public application API. |

`amiga-exec` owns shared Exec primitives used across L2; it must not absorb
every OS service. Move current unsafe screen/window code out of `amiga` before forbidding unsafe in
that crate. Preserve Rust `std` interfaces where they already describe the
operation correctly.

## Application subsystems

Each row gives the native L1 area, L2 home, and L3 surface. “New” means a
proposed crate, not a request to scaffold an empty crate now.

| Feature | L1 in `amiga-sys` | L2 crate and state | L3 in `amiga` | Boundary reason |
| --- | --- | --- | --- | --- |
| Native display and graphics | `graphics.library`, `intuition.library` screen/window calls, `diskfont.library`, display registers | **New `amiga-display`**: private screen, ViewPort, window core, RastPort, planar bitmap, palette, fonts, drawing, refresh, Copper, blitter, and hardware sprites | `screen`, `window`, `graphics`, `copper`, `blitter`, `sprite` | One owner for screen/ViewPort/bitmap/Chip DMA resources; no Copper–sprite–blitter crate cycle. |
| Intuition UI | `intuition.library`, `gadtools.library`, `asl.library` | Start in `amiga-display`: IDCMP, menus, gadgets, requesters, window events. Split out `amiga-intuition` only if size or independent use warrants it. | `window`, `menu`, `requester` | Menus and input retain a window; avoid a second competing window owner. |
| BOOPSI and ReAction | `intuition.library` class calls and ReAction class libraries | Existing `amiga-reaction`; extend typed attributes, object adoption, events, and disposal. Add a separate BOOPSI crate only if ReAction's dependency or class-authoring needs require it. | `ui` / `reaction` | Object lifetime and class ownership differ from window ownership. |
| Paula sound | `audio.device`, audio registers, Exec DMA and interrupts | **New `amiga-audio`**: channels, Chip RAM samples, playback and completion ownership; add other Amiga audio services as modules when needed | `audio` | Audio DMA and channel arbitration need their own state rules. |
| Direct input | `input.device`, `gameport.device`, `lowlevel.library` where available | **New `amiga-input`**: keyboard, mouse, joystick/gameport devices and event ownership. Window IDCMP stays with display. | `input` | Direct devices have different ownership and latency from window events. |
| AmigaDOS services | `dos.library` and DOS packets | **New `amiga-dos`**: assigns, locks, volumes, notifications, environment and process/handler operations. Migrate broad DOS code from `amiga-core` without changing callers abruptly. | `dos` for Amiga-only operations | Amiga-specific DOS semantics need a home; ordinary files and paths remain `std::fs`/`std::io`. |
| Workbench integration | `workbench.library`, `icon.library`, App* APIs | **New `amiga-workbench`**: startup message, tooltypes, icons, AppIcon/AppWindow/AppMenu and reply ownership | `workbench` | Workbench messages and icon resources need native lifecycle management. |
| Commodities | `commodities.library` | Existing `amiga-commodities`; complete broker activation, filters, hotkeys and queued event handling | `commodities` | Broker graph and message ownership differ from general Exec ports. |
| Datatypes | `datatypes.library` | **New `amiga-datatypes`**: objects, recognition, presentation, decoding and class authoring | `datatype` | Datatype objects/classes have native ownership and version rules. |
| ARexx | `rexxsyslib.library`, `rexxsupport.library` and Exec messages | **New `amiga-arexx`**: host/client ports, arguments, results, replies and shutdown | `arexx` | Message/result ownership is specific and easy to misuse. |

`amiga-display` starts as one native subsystem, consistent with the
[screen/window foundation](display-screen-window-api.md) and
[Copper-first design](copper-api-design.md). Its internals can have modules
without new crates. `amiga::animation` can later compose display, audio,
input, and timer handles; no animation L2 crate is needed until a distinct
native ownership problem appears. Copper still has a safe, typed L3 program
path and an explicit raw L1/L2 list path. L3 must not claim arbitrary register
writes are safe without proving resource, timing, and chipset constraints.

## Native extension and disk paths

These are safe L2 crates where expert users may prefer direct imports. Add an
L3 module only for a common workflow that removes real boilerplate.

| Feature | L1 in `amiga-sys` | L2 crate and state | L3 decision |
| --- | --- | --- | --- |
| Exec device clients | `OpenDevice`, `DoIO`, `BeginIO`, `AbortIO`, `CloseDevice` and device commands | `amiga-exec` shared request/port primitive; device-specific modules or crates only when commands need distinct state rules | Direct L2 for generic devices; `amiga::input`/`audio` etc. for common devices. |
| Block media and SCSI | Trackdisk/SCSI device commands and expansion discovery | Existing `amiga-blockdev` | `amiga::disk` for safe discovery and common operations; keep specialist commands direct L2. |
| RDB metadata | Raw block I/O below format layer | Existing `amiga-rdb`, a pure Amiga disk-format crate | Direct crate. No artificial L1 or L3 layer for parsing bytes. |
| Mounts and DOS nodes | `expansion.library`, DOS device nodes | Existing `amiga-mount` | `amiga::disk` only for common safe mount flows. |
| DOS handlers/filesystems | DOS packets, ports, locks | Existing `amiga-handler`; extend typed packet/lock/stream ownership | Direct L2; consider `amiga::handler` for safe application scaffolding. |
| Libraries, devices, classes, ROM residents | Exec resident structures, vectors and callback ABI | Existing `amiga-resident` and `amiga-library-macros` | Safe authoring macros and typed scaffolding through `amiga`; advanced lifecycle through L2. |
| BSD sockets | `bsdsocket.library` | Existing `amiga-bsdsocket` for native-specific behavior | `std::net` is normal path; direct L2 when BSD socket details matter. |

## Other crates and scope

- `amiga-runtime` is startup and ABI plumbing, not a subsystem API layer.
- `amiga-core` remains only as compatibility during the Exec/DOS migration;
  new subsystem code uses `amiga-exec` directly.
- `amiga-hunk` is an Amiga binary-format/tooling crate, outside the runtime
  L1/L2/L3 chain.
- `amiga-fileops`, `amiga-qoi`, and `amiga-nfs` contain portable file,
  image, or protocol logic. Keep them outside this Amiga-specific API map.
- Clipboard, serial, printer, and similar device services start with
  shared `amiga-exec` primitives and focused modules. Create separate L2
  crates when lifecycle or dependency evidence calls for them.
- `iffparse.library` is a distinct native service. Add an `amiga-iff` L2 crate
  when a real datatype, sound, or animation client needs it; do not bury a
  shared IFF parser inside `amiga-datatypes`.
- CPU and chipset capability probes belong in `amiga-exec` and
  `amiga-display`; runtime/compiler dispatch should not require a public crate
  for each processor or chip revision. Native RTG needs its own display
  backend only when implemented; it must not silently inherit chipset rules.

## Build order and dependency rule

1. Extract shared L2 Exec ownership into `amiga-exec`: libraries, ports,
   signals, messages, I/O, memory, and event wait. Re-export existing types
   from `amiga-core` during migration; move remaining L3 unsafe internals down.
2. Build `amiga-display` around one screen/window/ViewPort lifetime. Add Copper,
   bitmap, blitter, and sprite paths against the same resource model.
3. Complete existing `amiga-commodities` and `amiga-reaction` against shared
   events/ownership; build `amiga-audio`, `amiga-input`, `amiga-dos`,
   `amiga-workbench`, `amiga-datatypes`, and `amiga-arexx` as demand reaches them.
4. Add L3 modules only as safe L2 operations become available; then enforce
   `#![forbid(unsafe_code)]` in `amiga` and its default examples.

L2 crates may depend on `amiga-exec` and `amiga-sys`, never on `amiga` or each
other in a cycle. L3 composition retains the underlying Amiga concepts and
does not add hidden allocation, copying, polling, or per-frame checks. Track
minimum OS versions, native tests, code size, and unsupported operations in
the subsystem coverage matrix as each surface is implemented.
