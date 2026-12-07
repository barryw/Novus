# Novus

Novus is a Rust toolchain and SDK for native AmigaOS software on 68020 and
newer processors. This repository contains a Rust compiler fork, patched LLVM
M68k tools, an ELF-to-Amiga Hunk linker, AmigaOS support in Rust's standard
library, and Amiga SDK crates. Programs use Rust syntax and semantics; there
is no separate Novus language.

**Status:** macOS arm64 and Linux x86_64 host builds pass, and selected generated
binaries run on Miggy1200 and FS-UAE. This is a development checkout, not yet
a self-contained release. The standard library and all project lifecycles are
not fully certified. An upstream `coretests` Hunk passed on FS-UAE 68040:
2,725 passed, 5 ignored, and 247 panic tests filtered because target uses
panic-abort. Windows host builds are untested.
An upstream `alloctests` Hunk also passed on FS-UAE 68040 with 64 MiB Fast
RAM: 1,239 passed, 144 ignored, and 120 filtered by the panic-abort harness.
Upstream `std` integration suites passed selected path, time, synchronization,
thread-local, process, and pipe tests; full `std` certification remains open.
Upstream `std::fs` unit tests passed 107 cases on FS-UAE 68020, with one
ignored; whole `std` unit suite remains under qualification.

## Repository layout

| Path | Contents |
| --- | --- |
| [`toolchain/rust`](toolchain/rust) | Forked Rust compiler and standard library, with patched LLVM source under `src/llvm-project`. |
| [`toolchain/amiga-link`](toolchain/amiga-link) | Linker driver, startup code, and Hunk conversion. |
| [`toolchain/crates`](toolchain/crates) | Amiga SDK crates, nine project starters, and target tests. |
| [`toolchain/smoke`](toolchain/smoke) | Host linker checks and FS-UAE runners. |
| [`hardware-evidence`](hardware-evidence) | Saved results from Amiga hardware and emulator runs. |
| [`docs/novus-prd.md`](docs/novus-prd.md) | Product goals and migration requirements. |

Upstream source revisions and fork status: [`toolchain/UPSTREAM.md`](toolchain/UPSTREAM.md).

## Build a Shell program

Build LLVM first, then Rust. These commands need Python 3, CMake, Ninja, a
native C/C++ toolchain, and access to Rust's pinned stage-0 bootstrap downloads.
They produce separate host trees at `toolchain/dist/<host>/llvm` and
`toolchain/dist/<host>/rust`.

```sh
python3 toolchain/build-toolchain.py llvm
python3 toolchain/build-toolchain.py rust
```

Install an Amiga NDK locally and point `AMIGA_NDK` at its directory. NDK files
are not shipped in this repository. Then create and build a project:

```sh
toolchain/new-project.sh cli hello-amiga
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py cli hello-amiga
```

Output: `toolchain/crates/target/m68020-unknown-amigaos/release/hello-amiga`.
Copy that Hunk executable to an Amiga and run it from Shell. Project source
starts at `toolchain/crates/projects/hello-amiga/src/main.rs`.

`new-project.sh` also creates Workbench, commodity, shared-library, device,
handler, BOOPSI, datatype, and ROM projects. Executables use
`build-executable-llvm.py`; resident modules use `build-resident-llvm.py`.
Commands, artifact formats, and native test status are in
[`toolchain/README.md`](toolchain/README.md) and
[`toolchain/PROJECT_TYPES.md`](toolchain/PROJECT_TYPES.md).

## SDK design

| Layer | Crates | Role |
| --- | --- | --- |
| L1: NDK | `amiga-sys` | Every NDK 3.2 type, constant, and vector. Each vector is a reviewed safe method or an `unsafe` one with its stated contract. |
| L2: common behavior | `amiga-core`, `amiga-resident`, and subsystem crates | Resource handling and reusable OS operations; contains FFI and unsafe code. |
| L3: applications | `amiga` | Intended safe, intuitive access to Amiga features. |

L3 still contains unsafe code and does not yet cover all Amiga features.
Moving its unsafe internals into lower layers and enforcing
`#![forbid(unsafe_code)]` in L3 remain required work. Developers can use L1
when direct NDK control is needed.

## Current limits

- Rust `std` has AmigaOS backends and selected native probes. Full API coverage
  and upstream `std` test-suite qualification remain open; the `coretests` and
  `alloctests` panic cases remain unrun: [`stdlib audit`](toolchain/STDLIB_PORT_AUDIT.md).
- CPU profiles and optimization status: [`CPU profiles`](toolchain/CPU_PROFILES.md).
- Project lifecycle evidence: [`project types`](toolchain/PROJECT_TYPES.md).
- No installed `novus` command yet bundles compiler, LLVM tools, target
  libraries, and NDK bindings. The builders above require this checkout and a
  local NDK.

Detailed requirements and qualification results: [`PRD coverage`](toolchain/PRD_COVERAGE.md).
