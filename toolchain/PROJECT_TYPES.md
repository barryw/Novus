# Rust project type status

`new-project.sh` scaffolds all nine project kinds. `build-executable-llvm.py`
builds Shell, Workbench, commodity, and handler programs with packaged Rust,
LLVM MC, LLD, and `llvm-amiga-hunk`. `build-resident-llvm.py` builds libraries,
devices, BOOPSI classes, datatypes, and ROM resources with the same LLVM tools.
Both build paths work on macOS arm64 and Linux x86_64. `crates/build.sh` and
`crates/build-resident.sh` now dispatch to these LLVM builders.

| Type | Starter | LLVM artifact | Native execution evidence |
| --- | --- | --- | --- |
| Shell | `cli-stub` | Hunk on Mac/Linux | FS-UAE prints expected output without stack warning; vamos output passes but reports a stack warning not reproduced in FS-UAE |
| Workbench | `first-app` | Hunk + icon on Mac/Linux | Pending window and Workbench launch check |
| Commodity | `commodity-stub` | Hunk + icon on Mac/Linux | Pending full OS with `commodities.library` |
| Shared library | `library-stub` | Resident Hunk + FD, SFD, C headers, LVO lock on Mac/Linux | Two libraries loaded, vectors called, and closed in vamos; per-opener state, register arguments from a clang C client, open counts, expunge, and memory pass in FS-UAE on Kickstart 2.04 and 3.2 |
| Exec device | `device-stub` | Resident Hunk on Mac/Linux | `OpenDevice`, supported/unknown `BeginIO`, `CloseDevice` pass in FS-UAE; `deviceprobe` passes queued, aborted, flushed, and quick I/O, units, exclusive units, `NSCMD_DEVICEQUERY`, expunge, and memory on Kickstart 2.04 and 3.2 |
| DOS handler | `handler-stub` | Handler Hunk on Mac/Linux | Startup, unsupported packet, and stop pass in FS-UAE |
| BOOPSI class | `boopsi-stub` | Resident Hunk on Mac/Linux | `OpenLibrary`, `NewObjectA`, Rust method, `DisposeObject` pass in FS-UAE; `DoMethodA` probe passes |
| Datatype | `datatype-stub` | Class Hunk + DTYP on Mac/Linux | Descriptor and Hunk checked; identification and object lifecycle pending |
| ROM resource | `rom-stub` | Resident Hunk on Mac/Linux | `InitResident`, `OpenResource`, value, removal, unload pass in FS-UAE |

Library and device starters keep only safe macro definitions active. Commented
trait examples list lower-level lifecycle hooks and explain when to replace the
macro path. BOOPSI and datatype starters comment optional hooks, class IDs,
and dependencies. ROM starter comments its optional initializer. Shell,
Workbench, commodity, and handler starters annotate optional behavior.

`#[amiga_library]` creates ordered Exec exports with register arguments,
optional per-opener bases, and generated `.fd`, `.sfd`, clib, proto, and
inline headers in `NAME-dev/`. `#[amiga_device]` creates units served by
their own tasks, with safe payload slices, quick I/O, `AbortIO`, and the
standard commands. `amiga_core::resident::{LibraryHooks, DeviceHooks}` remain
full-control paths for custom vectors and hardware interrupts.

## Changing a published library

Clients compile each function's LVO into their code: -30 for the first
`#[export]`, then -36, -42, and so on, after Open, Close, Expunge, and a
reserved vector at -6 to -24.

- Add new functions only at the end, and raise `version`.
- Never reorder, remove, or insert in the middle, and never change a published
  function's arguments, registers, or result. A changed function is a new
  function at the end. To retire one, keep its slot as a stub that returns an
  error, marked `#[export(private)]` (private in the `.fd`).
- A public base structure only grows at the end.
- Devices: a published command number never changes meaning.

The LVO lock enforces the library rules. Publish by copying `NAME-dev/NAME.lvo`
from the build into the project directory and committing it; any change to a
locked function is then a compile error that names the function and the fix.
After adding functions at the end, copy the new lock over the old one. A
deliberate break needs a new library name, not an edited lock.

## Release gates

Do not claim datatype, commodity, or Workbench lifecycle support until native
checks pass. Miggy1200 hardware runs and CPU-specific
optimization are separate release gates.
