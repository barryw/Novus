# Novus repository

Novus is a Rust and LLVM toolchain for native 68020+ AmigaOS binaries. Rust is
the language. There is no separate Novus language, C# compiler, or VBCC build
path in this repository. Current source lives under `toolchain/`.

Target developer flow: install one Novus distribution, create or open a Rust
project, build an Amiga Hunk without setting tool paths or writing unsafe code.
Current scripts and SDK have gaps; do not claim this flow is complete.

SDK boundaries:

- L1 `amiga-sys`: raw NDK mapping and explicit unsafe operations.
- L2 `amiga-core`, `amiga-resident`, and subsystem crates: native ownership,
  behavior, FFI, and isolated unsafe implementation.
- L3 `amiga`: application APIs; source must eventually enforce
  `#![forbid(unsafe_code)]`. Normal developers should not need unsafe.

Preserve Rust semantics and `std` APIs. Validate target builds in FS-UAE and
changed binaries on Miggy1200 where hardware behavior matters. Functional CPU
profile passes do not prove CPU-specific optimization. Track gaps in
`toolchain/STDLIB_PORT_AUDIT.md`, `toolchain/CPU_PROFILES.md`, and
`toolchain/PRD_COVERAGE.md`.
