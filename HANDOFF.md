# Novus handoff — 2026-12-04

## Stopping point

Branch: `feat/novus-rust-migration`. Memory qualification commit: `69fdd87f52`
(`test: qualify m68k memory primitives across CPU profiles`). No qualification
process from this pass remains active. Miggy1200 CD0 was ejected,
test ISO deleted, and board settings matched the pretest snapshot.

Novus remains a development checkout, not a certified distribution. Rust and
LLVM forks, AmigaOS `std` backends, SDK crates, and LLVM Hunk builders live under
[`toolchain/`](toolchain/). Keep Rust syntax and `std` semantics. Do not revive
the legacy language or VBCC path.

## Qualified in latest pass

- `stdcheck` now directly calls `memcpy`, `memmove`, and `memset` over zero,
  boundary, unaligned, overlapping, and fill-byte cases. Each result uses an
  independent per-byte oracle; return pointers and untouched bytes are checked.
- Fresh CPU-selected Hunks passed focused memory checks and all eight
  `stdcheck` runtime groups on matching FS-UAE 68020, 68030, 68040, and 68060
  profiles. M68020 Hunk also passed all eight groups on Miggy1200 without Guru.
  [Board screenshot and hashes](hardware-evidence/2026-12-04/README.md).
- Linked M68040, M68060, and M68080 `memcpy` contain `MOVE16`; M68020 does not.
  Existing assembly implementation is in
  [`m68k.s`](toolchain/rust/library/compiler-builtins/compiler-builtins/src/mem/m68k.s).
  M68080 Hunk links, but no Apollo execution exists. FS-UAE's 68060 profile
  reports M68040 inside guest; physical 68060 behavior and throughput remain
  unqualified. These functional checks establish correctness of exercised
  paths, not optimal speed.
- Prior current-source upstream `alloc::io` integration group passed 127 tests,
  2 ignored on FS-UAE 68020 and Miggy1200; see
  [`STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md). Earlier upstream
  `core`, `alloc`, and `std` results, exclusions, and exact limits are there.

## Open work

1. Complete [`stdlib status and function inventory`](toolchain/STDLIB_PORT_AUDIT.md).
   Important unresolved contracts include panic/unwind exclusions, AmigaDOS
   atomic create/append/replacement and durable sync, unqualified OS error
   paths, and a linked-two-`std` TLS/exit regression. Mark truly unavailable
   APIs `Unsupported` with clear docs; fix implementable runtime defects.
2. Qualify CPU-specific instruction legality, code size, and measured speed.
   Run M68040/60/Apollo binaries on physical CPUs before claiming native
   optimization. Preserve baseline-safe selection. See
   [`CPU_PROFILES.md`](toolchain/CPU_PROFILES.md).
3. Finish SDK ownership and safe L3 APIs, then enforce
   `#![forbid(unsafe_code)]` in `amiga`. Qualify remaining Workbench,
   commodity, and datatype lifecycle paths. See
   [`PRD_COVERAGE.md`](toolchain/PRD_COVERAGE.md) and
   [`PROJECT_TYPES.md`](toolchain/PROJECT_TYPES.md).
4. Build one installed `novus` distribution that bundles Rust, LLVM, target
   libraries, and lawful NDK bindings. Current builders require checkout and
   local NDK. Windows host build remains deferred.

## Resume checks

Use [`README.md`](README.md) for host build prerequisites. On this Mac, local
NDK is `/Users/barry/Emulation/Amiga/A4000-DH0/Development/NDK_3.2R4`.
Rebuild CPU-selected `stdcheck` with a fresh `CARGO_TARGET_DIR` and
`CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS=-Ctarget-cpu=M680XX`, for example:

```sh
AMIGA_NDK=/Users/barry/Emulation/Amiga/A4000-DH0/Development/NDK_3.2R4 \
CARGO_TARGET_DIR=/private/tmp/novus-stdcheck-040 \
CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS=-Ctarget-cpu=M68040 \
python3 toolchain/build-executable-llvm.py cli stdcheck

NOVUS_CPU=68040 \
NOVUS_PROGRAM=/private/tmp/novus-stdcheck-040/m68020-unknown-amigaos/release/stdcheck \
python3 toolchain/smoke/test-cli-fsuae.py --package=stdcheck
```

`--mode=memory` runs only the focused memory group. Build artifacts under
`/private/tmp` are disposable; rebuild after Mac maintenance if absent.

## Working tree at handoff

Separate, uncommitted PRD/SDK design edits were present before this handoff:
`docs/novus-prd.md`, `toolchain/CPU_PROFILES.md`, `toolchain/PRD_COVERAGE.md`,
and six untracked `docs/*-design.md`/difference/map files. They belong to
other ongoing work; inspect ownership before staging or changing them. The
memory qualification commit staged only its own CPU profile hunk.
