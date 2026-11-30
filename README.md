# Novus

Novus is a Rust toolchain for native 68020+ AmigaOS software. It contains a
Rust compiler fork, LLVM M68k tools, an ELF-to-Amiga Hunk linker, an AmigaOS
port of Rust `std`, and a three-layer Rust SDK. Novus uses Rust syntax and
semantics. There is no separate Novus programming language.

## Repository

- [`toolchain/rust`](toolchain/rust): Rust compiler, standard library, and LLVM source.
- [`toolchain/amiga-link`](toolchain/amiga-link): Rust linker driver and Amiga startup code.
- [`toolchain/crates`](toolchain/crates): SDK crates, project starters, and native tests.
- [`toolchain/smoke`](toolchain/smoke): linker and FS-UAE checks.
- [`hardware-evidence`](hardware-evidence): Amiga and FS-UAE results for Rust-generated binaries.

## SDK layers

| Layer | Crates | Contract |
| --- | --- | --- |
| L1: NDK | `amiga-sys` | Direct AmigaOS types, constants, and vectors for explicit low-level control. |
| L2: behavior | `amiga-core`, `amiga-resident`, and subsystem crates | Own resources, isolate FFI and unsafe code, expose common operations. |
| L3: applications | `amiga` | Cover Amiga features through safe, intuitive APIs. Crate source and normal application code should require no `unsafe`. |

The L3 source still contains unsafe code. Moving those internals into L2 and
enforcing `#![forbid(unsafe_code)]` at L3 are open work. Raw NDK access remains
available through L1 for developers who need it.

## Build from source

Build separate host Rust and LLVM components with:

```sh
python3 toolchain/build-toolchain.py llvm
python3 toolchain/build-toolchain.py rust
```

Development project builders live in [`toolchain/README.md`](toolchain/README.md).
They currently require a local Amiga NDK for generated bindings. A single
installed Novus command that bundles host tools, target libraries, and NDK
bindings remains to be built. Do not describe this checkout as a finished
one-command distribution.

Current functional and CPU limits: [`toolchain/STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md),
[`toolchain/CPU_PROFILES.md`](toolchain/CPU_PROFILES.md), and
[`toolchain/PROJECT_TYPES.md`](toolchain/PROJECT_TYPES.md). Product requirements:
[`docs/novus-prd.md`](docs/novus-prd.md).
