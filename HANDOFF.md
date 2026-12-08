# Novus handoff — 2026-12-06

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
- Linked M68040 and M68060 `memcpy` contain `MOVE16`; M68020 does not.
  Existing assembly implementation is in
  [`m68k.s`](toolchain/rust/library/compiler-builtins/compiler-builtins/src/mem/m68k.s).
  Apollo 68080 support was removed (untestable). FS-UAE's 68060 profile
  reports M68040 inside guest; physical 68060 behavior and throughput remain
  unqualified. These functional checks establish correctness of exercised
  paths, not optimal speed.
- Prior current-source upstream `alloc::io` integration group passed 127 tests,
  2 ignored on FS-UAE 68020 and Miggy1200; see
  [`STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md). Earlier upstream
  `core`, `alloc`, and `std` results, exclusions, and exact limits are there.

## Work after that commit

Committed on 2026-12-05. The `std` items passed FS-UAE 68020 and Miggy1200;
the commodity fix passed FS-UAE only. See [board evidence](hardware-evidence/2026-12-04/README.md) and
[`STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md).

- `std::fs`: exclusive `create_new`, append writes, `rename` replacing a
  closed file, and handler-flush `sync_all`/`sync_data`. Best effort; limits
  are in rustdoc and the audit.
- `std::process`: `Child::kill` sends Ctrl-C; `env_remove`/`env_clear` act on
  the child's local variables. Global `ENV:` stays visible.
- Panic unwinding: LLVM M68k unwind-info fixes, `amiga-link` keeps exception
  tables, and `library/unwind/src/amigaos.rs` is the unwinder. Target default
  is now `panic = "unwind"`; the crate workspace still builds `panic = "abort"`.
  Build an unwind `stdcheck` with a separate `CARGO_TARGET_DIR` and
  `CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS=-Cpanic=unwind`, then run
  `test-cli-fsuae.py --package=stdcheck --mode=unwind`. Upstream test Hunks
  now build with unwinding; pass `--should-panic` to `test-upstream-fsuae.py`.
  The 68020 profile is cycle-exact and runs at real A1200 speed (`coretests`
  takes about two hours); `--warp` removes the frame throttle without
  changing emulated timing and cuts that to about 18 minutes. Process
  tests need `--queue-handler-root` for `PIPE:`.
- All 32 upstream `std`, `coretests`, and `alloctests` Hunks pass on FS-UAE
  68020 under warp (5,694 tests, 6 upstream-ignored) and the four large ones
  ran on Miggy1200; `std`, `core`, and `alloc` doctests pass on FS-UAE 68040
  and 68020 except fifteen `random` examples that need `novusrng.library`
  and pass on Miggy1200. Counts and hashes are in the audit's
  "Final toolchain evidence" section.
- FS-UAE sometimes stalls on its directory drive even with no Novus code
  running. `test-upstream-fsuae.py` boots again from a stalled test and
  prints `stalled at`; the same test stalling twice fails the run.
- Backtraces print function names from `<program>.sym`, which `amiga-link`
  writes beside each executable.
- LLVM MergeFunctions no longer merges pointer-returning with
  integer-returning functions on m68k (A0 against D0).
- `inline-fpu`: opt-in FPU instructions for 68040/68060 builds. Checked on
  FS-UAE 68040 only; no real 68040/68060 has run it. See
  [`CPU_PROFILES.md`](toolchain/CPU_PROFILES.md#inline-fpu-code-6804068060).
- `std::time` reads the GMT offset once per program.
- Apollo 68080 and IPv6 support were dropped: neither can be tested here.
- Backtrace and crash reports: a Hunk with static alignment above 8 runs
  from a relocated copy, which has no segment header. Hunk lookup in
  `sys/pal/amigaos/crash.rs` now reads the copy's bounds from the startup
  metadata, and the stack scan checks every even address.
- `amiga_core::commodities` (then its own crate): `Broker::next_event`
  delivers queued commands before Ctrl-C.
- Ctrl-C: `std` ends the program with `***Break` and code 5 when the main
  thread sleeps, blocks, or does DOS I/O with Ctrl-C pending.
  `std::os::amigaos::process::set_break_exit(false)` turns that off.
- `build-toolchain.py llvm` pins the macOS deployment target to the host's
  major version, so point updates no longer invalidate precompiled headers.
  A major macOS upgrade still rebuilds LLVM in full.
- Miggy1200 runs go through host `beast`: helpers live in
  `/home/barry/Git/A1200-ULX3S/tests` (`web_rpc_smoke`, `web_remote_input`,
  `web_screenshot`). Build the ISO there with `genisoimage -R -J`, files mode
  0755. The board's web interface needs its access code.
- `git stash` entry 0 holds an unbuilt SDK refactor (L3 unsafe moved into
  `amiga-core`, new `amiga-display`). The SDK consolidation below supersedes
  it.

## Heap allocator and typed memory

Counts and hashes are in the audit's "Heap allocator and typed memory"
section and [board evidence](hardware-evidence/2026-12-05/README.md).

- Global allocator: layouts up to 512 bytes come from 32 KiB chunks with one
  free list per 8-byte size class (`sys/alloc/amigaos.rs`). Larger layouts
  are still one `AllocMem` each. Chunks are freed at exit only.
- `std::os::amigaos::memory::{Chip, Fast, Public}` are `Allocator` types, so
  `Vec<u16, Chip>` in a signature makes the compiler reject other memory.
- `stdcheck --novus-check allocbench` times the allocator.
- Recertified on FS-UAE (all 32 upstream Hunks, doctests, SIMD, ten
  third-party crate suites) and Miggy1200.
- The board runner on `beast` now checks that a Shell took its keystrokes
  before it starts; open one with Right Amiga+E, `NewShell`. The board's RPC
  port is 8080.

## Tuning and the first showcase, 2026-12-06

The M68k backend, the memory routines, the allocator, the default hasher,
`Instant`, and TLS were tuned and everything was requalified on FS-UAE; see
"Code generation and runtime tuning" in
[`STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md). On 2026-12-08
the `alloc` unit tests, `alloctests`, `coretests` and the `stdcheck` ndk
mode ran on Miggy1200 and passed
([evidence](hardware-evidence/2026-12-08/README.md)); the other `stdcheck`
modes of the tuned build have not run there.

[`showcase/zmachine`](showcase/zmachine/README.md) is a Z-machine
interpreter (story versions 3, 4, 5, 8) built with the toolchain as an
ordinary `std` program. It passes the czech and praxix conformance stories
on FS-UAE and on Miggy1200
([evidence](hardware-evidence/2026-12-06/README.md)). It has no unsafe
code, keeps the engine apart from its input and output, and plays on a
40- or 80-column screen of its own with `--screen 40|80`; that build passed
czech, and praxix on its own screen, on Miggy1200 on 2026-12-08
([evidence](hardware-evidence/2026-12-08/README.md)).

`amiga-sys` (L1) covers all 76 libraries, devices and resources of NDK 3.2:
a typed handle per library with every vector as a method (checked pointers,
`BPTR`, C strings, tag lists, version levels). Every one of the 1295 vectors
has been reviewed against its Autodoc and has a verdict, which the generator
enforces (a library or vector without one fails the build): the vectors not
named in `curated/<library>.review` are safe methods written by hand in
`crates/amiga-sys/src/curated/<library>.rs` or C-variadic raw forms; the
review files hold 718 verdicts, 120 `safe` and 598 `unsafe` with the exact
contract as their `# Safety` text. Safe guards now span libraries (a
window's or screen's RastPort, bitmap and colour map, BOOPSI objects and
ReAction windows, device I/O and timer requests, commodities, ARexx ports,
the DOS list, clipboard, ASL, icons). Defects of the OS that the safe methods
shield programs from are listed in `toolchain/OS_DEFECTS.md`. Checks:
`tools/ndkgen` unit tests; `smoke/test-ndk-typecheck.py` (377 programs that
must or must not compile, a build that names every raw vector, 102
documentation examples); `stdcheck --novus-check ndk` with a runtime check
per library (Kickstart 2.04, 3.0, 3.1 and 3.2 from ROM, and 3.2 with the
AmigaOS 3.2 disk libraries, on FS-UAE), and `--novus-check ndk-only NAME...`
for single libraries. On 2026-12-08 the whole ndk check, the self-tests of the five
window showcases and zmachine's conformance stories passed on Miggy1200
([evidence](hardware-evidence/2026-12-08/README.md)). `amiga-core` (L2)
predates this and is expected to be rewritten on top of it.

## SDK consolidation, 2026-12-08

The SDK is three crates: `amiga-sys` (L1), `amiga-core` (L2) and `amiga`
(L3), plus `amiga-macros` for the resident proc macros. The former subsystem
crates are modules of `amiga-core` (`reaction`, `commodities`, `handler`,
`bsdsocket`, `nfs`, `blockdev`, `mount`, `rdb`, `hunk`, `fileops`, `qoi`,
`runtime`, `resident`), and the window, memory and hardware code that was in
`amiga` is `amiga_core::{display, mem, hardware}`. `amiga` forbids unsafe code
and re-exports what it exposed before; `amiga::layout` replaces the layout
crate. Features: `amiga-core/runtime` (compact runtime, `amiga`'s `compact`)
and `amiga-core/resident` each define the panic handler; build one package at
a time. Paths changed, behaviour and APIs did not; the L2/L3 API redesign is
next. Map: [`docs/amiga-sdk-crate-map.md`](docs/amiga-sdk-crate-map.md).

`toolchain/bench/cratebench` and `toolchain/bench/sdkbench` time candidate
third-party crates against hand-written code on the target. No list of
approved crates has been written down yet.

Emulator runs can be made on a Linux host (FS-UAE under Xvfb). The launcher
used for that is a scratch script, not in the repository.

Stacks: main and spawned threads default to 256 KB since 2026-12-07;
`-C link-arg=--stack=BYTES` sets the main thread's. Rust functions check the
stack on entry (target feature `stack-check`, on by default, stripped with
`-Ctarget-feature=-stack-check`); an overflow ends the program with a report
and exit code 20. Each link writes `<program>.stack` and fails if one frame
is as large as the main stack. See "Stacks" in `toolchain/README.md`.

Open: outside `std` programs a failed stack check is an unhandled TRAPV
(Software Failure); the SDK's entry points must run on stacks they own and
return an error instead. Static constructors unverified; keys typed while `zmachine` loads can be
lost.

## AmigaOS 2.04 support in `std`

`std` must run on Kickstart 2.04 (V37) and later. On 2026-12-06 `stdcheck`
passed eleven modes, the process modes included, on FS-UAE with Kickstart
2.04, 3.0, 3.1, and 3.2, after four fixes: `io::pipe()` no longer raises a
"Please insert volume PIPE:" requester, `fs::remove_dir_all` finishes its
directory scan before deleting, child stderr is redirected through `pr_CES`
below V47, and the `Command::output()` capture directory name fits the 2.04
RAM disk. Details
and the full requalification are in
[`STDLIB_PORT_AUDIT.md`](toolchain/STDLIB_PORT_AUDIT.md).

Run an older ROM with `NOVUS_PROFILE=a3000 KICKSTART=<rom>` (2.04 needs the
A3000 profile) or `NOVUS_PROFILE=68020 KICKSTART=<rom>` (3.0, 3.1) before
`python3 toolchain/smoke/test-cli-fsuae.py --package=stdcheck`. The ROMs are
Amiga Forever files and need `rom.key` beside them. Miggy1200 is AGA and
cannot run 2.04.

`std::os::amigaos::version` gives the OS version (`os()`), any library's
version (`library(name)`), and named constants from `OS_2_04` to `OS_3_2`.

Child stderr below V47: `NP_Error` does not work there, so the child entry
stub sets the child's `pr_CES`, and `std` reads `pr_CES` before falling back
to `Output()`. `Command::output()` and stderr redirection now work on 2.04,
3.0, and 3.1.

SDK rules agreed with the owner, for the `amiga*` crates (not started):

- A Novus program must never Guru because of an old library. Each safe
  function that needs a newer library version checks `lib_Version` itself
  and returns an error. NDK `.sfd` files carry the minimum version per
  function. A token type that proves a version check was made is optional
  on top of that.
- APIs say in their types when a buffer has to be chip RAM. The table of
  such arguments, with sources, is
  [`CHIP_MEMORY.md`](toolchain/CHIP_MEMORY.md); its "Not documented" rows
  need tests on Miggy1200.

## Open work

1. Complete [`stdlib status and function inventory`](toolchain/STDLIB_PORT_AUDIT.md).
   Important unresolved contracts include unqualified OS error paths, a
   linked-two-`std` TLS/exit regression. Mark truly unavailable
   APIs `Unsupported` with clear docs; fix implementable runtime defects.
2. Qualify CPU-specific instruction legality, code size, and measured speed.
   Run M68040/60 binaries on physical CPUs before claiming native
   optimization. Preserve baseline-safe selection. See
   [`CPU_PROFILES.md`](toolchain/CPU_PROFILES.md).
3. Finish SDK ownership and safe L3 APIs (`amiga` already forbids unsafe
   code; its API redesign is next). Qualify remaining Workbench,
   commodity, and datatype lifecycle paths. See
   [`PRD_COVERAGE.md`](toolchain/PRD_COVERAGE.md) and
   [`PROJECT_TYPES.md`](toolchain/PROJECT_TYPES.md).
4. Run an `inline-fpu` build on a real 68040 or 68060. Open questions there:
   the `exp(-inf)` result seen on FS-UAE, and 68060 behavior, which FS-UAE
   cannot show. Also find the cause of the soft-float reference
   failures seen only under FS-UAE warp mode
   ([`CPU_PROFILES.md`](toolchain/CPU_PROFILES.md#inline-fpu-code-6804068060)). Run the portable SIMD suite on 68020.
5. Build one installed `novus` distribution that bundles Rust, LLVM, target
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

Clean. The PRD/SDK design edits that sat uncommitted beside this work
(`docs/novus-prd.md` and six `docs/*.md` design, difference, and map files)
were committed as they stood in their own commit on 2026-12-05; they are
drafts from separate SDK design work and were not reviewed in this pass.
