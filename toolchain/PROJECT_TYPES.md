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
| Shared library | `library-stub` | Resident Hunk on Mac/Linux | Two libraries loaded, vectors called, and closed in vamos; `mathutils` add/multiply checked |
| Exec device | `device-stub` | Resident Hunk on Mac/Linux | `OpenDevice`, supported/unknown `BeginIO`, `CloseDevice` pass in FS-UAE |
| DOS handler | `handler-stub` | Handler Hunk, `L:` file, and `DEVS:DOSDrivers` mount file + icon on Mac | FS-UAE KS 3.2: `ramfs-handler`, `upper-handler`, and `handler-stub` mount from their dropped files and pass Shell, `std::fs`, and `Mount SHUTDOWN` checks; KS 2.04 passes the same checks through a MountList |
| BOOPSI class | `boopsi-stub` | Resident Hunk on Mac/Linux | `OpenLibrary`, `NewObjectA`, Rust method, `DisposeObject` pass in FS-UAE; `DoMethodA` probe passes |
| Datatype | `datatype-stub` | Class Hunk + DTYP on Mac/Linux | Descriptor and Hunk checked; identification and object lifecycle pending |
| ROM resource | `rom-stub` | Resident Hunk on Mac/Linux | `InitResident`, `OpenResource`, value, removal, unload pass in FS-UAE |

Library and device starters keep only safe macro definitions active. Commented
trait examples list lower-level lifecycle hooks and explain when to replace the
macro path. BOOPSI and datatype starters comment optional hooks, class IDs,
and dependencies. ROM starter comments its optional initializer. Shell,
Workbench, commodity, and handler starters annotate optional behavior.

`#[amiga_library]` creates ordered Exec exports. `#[amiga_device]` creates
synchronous no-payload command dispatch. `amiga_core::resident::{LibraryHooks,
DeviceHooks}` remain full-control paths for custom state, buffers, units,
and asynchronous I/O. Do not claim datatype, commodity, or Workbench lifecycle
support until native checks pass. Miggy1200 hardware runs and CPU-specific
optimization are separate release gates.
