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
| DOS handler | `handler-stub` | Handler Hunk on Mac/Linux | Startup, unsupported packet, and stop pass in FS-UAE |
| BOOPSI class | `boopsi-stub` | `NAME.image`, `.gadget`, or `.class` Hunk on Mac/Linux | Image and gadget classes opened from `SYS:Classes`, objects made by class ID, attributes, drawing read back, methods, steady memory: FS-UAE Kickstart 3.2, 3.0, 2.04 |
| Datatype | `datatype-stub` | Class Hunk + DTYP on Mac/Linux | Identification, decoding, pixels read back, truncated file refused, MultiView display: FS-UAE Kickstart 3.2 |
| ROM resource | `rom-stub` | Resident Hunk on Mac/Linux | `InitResident`, `OpenResource`, value, removal, unload pass in FS-UAE |

Library and device starters keep only safe macro definitions active. Commented
trait examples list lower-level lifecycle hooks and explain when to replace the
macro path. BOOPSI and datatype starters are safe `#[amiga_class]` and
`#[amiga_datatype]` definitions. ROM starter comments its optional initializer. Shell,
Workbench, commodity, and handler starters annotate optional behavior.

`#[amiga_library]` creates ordered Exec exports. `#[amiga_device]` creates
synchronous no-payload command dispatch. `#[amiga_class]` creates a BOOPSI
class with instance data, attributes, handlers, and methods.
`#[amiga_datatype]` creates a picture datatype and its descriptor from a
decoder function. `amiga_core::resident::{LibraryHooks, DeviceHooks,
ClassHooks}` remain full-control paths for custom state, buffers, units,
raw dispatchers, and asynchronous I/O. Do not claim commodity or Workbench
lifecycle support until native checks pass. Miggy1200 hardware runs and CPU-specific
optimization are separate release gates.
