# Novus repository

Novus is a Rust and LLVM toolchain for native 68020+ AmigaOS binaries. Rust is
the language. There is no separate Novus language, C# compiler, or VBCC build
path in this repository. Current source lives under `toolchain/`.

Target developer flow: install one Novus distribution, create or open a Rust
project, build an Amiga Hunk without setting tool paths or writing unsafe code.
Current scripts and SDK have gaps; do not claim this flow is complete.

SDK boundaries (three crates in `toolchain/crates`; map in
`docs/amiga-sdk-crate-map.md`):

- L1 `amiga-sys`: raw NDK mapping and explicit unsafe operations.
- L2 `amiga-core`: native ownership, behavior, FFI, and isolated unsafe
  implementation. Subsystems (ReAction, Commodities, handlers, sockets, disks,
  residents, compact runtime, windows) are its modules, not separate crates.
- L3 `amiga`: application APIs; enforces `#![forbid(unsafe_code)]`. Normal
  developers should not need unsafe.
- `amiga-macros` holds the `#[amiga_library]`/`#[amiga_device]` proc macros,
  used through `amiga`.

Preserve Rust semantics and `std` APIs. Validate target builds in FS-UAE and
changed binaries on Miggy1200 where hardware behavior matters. Functional CPU
profile passes do not prove CPU-specific optimization. Track gaps in
`toolchain/STDLIB_PORT_AUDIT.md`, `toolchain/CPU_PROFILES.md`, and
`toolchain/PRD_COVERAGE.md`.

Always run resident library generator, ABI, lifecycle, and panic changes on
Miggy1200 before reporting them complete; FS-UAE alone is insufficient.
