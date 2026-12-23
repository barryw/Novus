# Novus implementation status and PRD coverage

Source requirements: [`docs/novus-prd.md`](../docs/novus-prd.md). This is a working audit, not release certification. Started: 2026-11-26.

The published compiler includes the Amiga library-vector, callback-register
and interrupt-server calling conventions. FS-UAE 3.1/3.2 and Miggy1200 ran
the [native ABI and RAM-backed device checks](crates/tests/fastcallprobe/README.md).
These checks cover the 68020 ABI. Other CPU profiles still require their own
hardware qualification.

The Miggy1200 RTG capture uses an owned card handle, a checked 2 MiB VRAM
aperture, and a staged DOS file. The A1200 RTGDump release matched all
345,626 indexed bytes and 691,226 RGB565 bytes on Miggy1200. After warmup,
seven free-memory readings across six more alternating screen tests were
23,200,416 bytes each. Both FS-UAE Kickstarts exercised protected
destinations, held files and failed writes. The 68020 replay covers failed
close, failed publication and failed rollback. If DOS cannot restore the
old name, the staging drawer retains the old contents. Power loss and other
board revisions remain untested.

Compact SDK hardware check: the opt-in A1200 `MiggyStats` port uses
`amiga::net::UdpSocket::renew_deadline`, `Exec::memory_snapshot`, and
`Dos::delay`. It sent seven valid 32-byte packets on Miggy1200, then Ctrl-C
returned to Shell without Guru. Its 12,612-byte Hunk is 1,428 bytes larger
than optimized native C. The A1200 repository's
`docs/miggy-stats-size-performance.md` records evidence; long-run resource
stability and safe RTG status access remain unqualified.

The SDK now also has a reviewed L1 Picasso96 mode-attribute vector and an
owned L2 `Picasso96` mode visitor, re-exported by L3 `amiga`. The opt-in
`ModeInventory` Rust port forbids unsafe code and listed the same four
Miggy1200 modes as C, returning RC 0 without Guru. Rust Hunk size was 8,676
bytes versus 10,000 for optimized native C. One alternating 15-launch
EClock session from CD measured 127.9 ms Rust versus 173.0 ms C per launch;
this includes CD and process startup, not isolated CPU work. FS-UAE without
P96 returned RC 20. The A1200 repository's
`docs/mode-inventory-size-performance.md` records evidence; build integration and
alternate Picasso96/board gates remain.

The Picasso96 L1 pixel vectors and L2 `TemporaryScreen::pixels` now give
applications bounded CLUT8/RGB565 access on an owned private screen. The
unsafe-free `FillCheck` preview passed its 20-case pixel oracle at both
depths on Miggy1200, RC 0 without Guru; FS-UAE without P96 returned RC 20.
Its 15,968-byte Hunk is 904 bytes larger than the corrected C fixture.
Median 128-fill times were 35.31/41.02 ms Rust versus 30.18/40.14 ms C at
8/16 bits. The A1200 `docs/rtg-fill-check-rust-port.md` has raw runs;
long-duration resources and alternate Picasso96 boards remain unqualified.

`Picasso96::private_bitmap` owns off-board packed-pixel storage and scopes row
access to a lock. The SDK explicitly initializes visible bytes before exposing
them. In FS-UAE, P96 3.7.0 returned nonzero pixels from a private bitmap even
when C requested `BMF_CLEAR`. On Miggy1200, the safe Rust `TransferABI` client
matched the C reference across all 6,144 sample pixels and its progress output.
After 32 allocation, transfer, lock and release cycles, Exec reported the same
23,161,608 bytes free. This covers system-memory bitmaps. See the A1200
`amiga/rtg/rust-transfer-abi/README.md` for bounds tests and reproduction.

## Source and build baseline

- Novus source lives under `toolchain/`. Rust and LLVM sources are local forks; provenance and patch status are in [`UPSTREAM.md`](UPSTREAM.md).
- Compiler and LLVM source revisions: [`UPSTREAM.md`](UPSTREAM.md). LLVM M68k delta from upstream import: [`llvm-m68k.patch`](llvm-m68k.patch). New LLD M68k and Hunk writer work is in the copied LLVM tree, outside that original patch inventory.
- Imported SDK mapping: L1 `amiga-sys` plus maintainer `ndkgen`; L2 `amiga-core`, with one module per subsystem; L3 `amiga`, which forbids unsafe code and re-exports L2 types. The crates were consolidated on 2026-12-08 (paths only); ownership overlaps between `amiga-core` modules remain.
- Amiga-specific compiler diagnostics are planned, not implemented. The [PRD note](../docs/novus-prd.md#amiga-specific-compiler-assistance-planned) calls for checks of statically knowable hardware and OS sharp edges in L1, L2, and L3 code, starting with suspicious Copper `WAIT` ordering, blitter completion, and Chip RAM placement; L2 must validate runtime-dependent behavior.
- Local NDK 3.2R4 is available for development. `amiga-sys` currently generates bindings at each build. LLVM build paths provide ELF implementations of `DoMethodA`, `CoerceMethodA`, and `DoSuperMethodA`; other used NDK helper functions still need ELF implementations. NDK-derived redistribution rights remain a release gate.
- Nine starter types now scaffold and build with LLVM on Mac and Linux. QOI remains an example under the datatype path; complete format decoding still needs validation. The PRD also calls for filesystem, ARexx, and resident templates: `#[amiga_handler]` (handler starter) and `#[arexx_host]` (`arexx-counter`) cover the first two; resident remains open. Project build scripts now dispatch to LLVM builders. Per-type status: [`PROJECT_TYPES.md`](PROJECT_TYPES.md).
- CPU acceptance is separate from CPU optimization. Mac and Linux accept 68020/30/40/60 for C/assembly and Rust smoke links; all use one generic schedule. Apollo 68080 support was removed on 2026-12-04 as untestable; later mentions are historical. `f32`/`f64` arithmetic helpers now dispatch to an installed FPU at runtime; direct FPU codegen and CPU-specific tuning remain open. The [processor difference inventory](../docs/cpu-differences.md) maps proposed compiler/runtime/L2 boundaries. See [`CPU_PROFILES.md`](CPU_PROFILES.md).
- Safe `amiga` runtime queries now report Exec CPU/FPU class, free chip/fast RAM, native chipset, and registered non-native display modes. Focused checks passed FS-UAE 68020/30/40/60 and Miggy1200; full `stdcheck` passed FS-UAE 68020 and Miggy1200. See [`hardware-evidence/2026-12-03`](../hardware-evidence/2026-12-03/README.md). FS-UAE 68060 reported M68040 through Exec; these queries do not change generated instructions or certify Apollo 68080 identification.
- M68k `ADDQ`/`SUBQ` instruction selection is present in 5,750 instructions of a freshly built `stdcheck` ELF; the corresponding Hunk showed a 22,120-byte net decrease across builds that also span an allocator feature-gate change. All 175 M68k LLVM tests pass. Fresh `stdcheck` and `threadcheck` Hunks pass FS-UAE 68020 and Miggy1200. Fresh upstream `std` unit Hunk completed 355 tests with 12 ignored across two emulator runs. CPU-specific scheduling remains open.
- M68k `BFFFO` now implements 32-bit Rust `leading_zeros()` on 68020+ with one instruction, including zero input. All 179 M68k LLVM tests pass. Rebuilt `stdcheck` passes full FS-UAE 68020 and Miggy1200 runs and focused FS-UAE 68030/40/60 runs using the same M68020 Hunk. Size is 935,012 bytes, a 12,712-byte net reduction from the prior qualified build. CPU-specific tuning and Apollo hardware remain open.
- M68k 32-bit `trailing_zeros()` now uses branch-free `BFFFO` lowering on 68020+. Codegen checks pass for all five 68020+ names, with software fallback on 68000; fresh `stdcheck` checks zero and nonzero inputs on FS-UAE 68020/30/40/60 and passes its full suite on FS-UAE 68020 and Miggy1200.
- M68k 8- and 16-bit leading/trailing zero counts now use `BFFFO` on 68020+ with defined zero behavior. Codegen checks pass for all five 68020+ CPU names; exhaustive host reference checks pass. Rebuilt `stdcheck` passes core checks on FS-UAE 68020/30/40/60 and its full suite on 68020 and Miggy1200. Fresh upstream `coretests` passes 2,725 tests (5 ignored) on 68040 and both 45-case u8/u16 groups on 68020. Fresh upstream `std` unit Hunk passes 355 tests (12 ignored) on both 68020 and 68040. Hardware evidence: [`2026-12-02`](../hardware-evidence/2026-12-02/README.md).
- Fresh upstream `coretests` linked with this backend passed 2,725 cases (5 ignored) on FS-UAE 68040 in one boot; its 45-case `num::u32` group also passed on 68020. Fresh upstream `std` unit Hunk passed 355 cases (12 ignored) on both 68020 and 68040 in one boot per CPU. Full fresh `coretests` qualification on 68020 remains open. Hunk hashes and conditions: [`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md).
- `toolchain/smoke`, crate tests, and hardware evidence are current verification paths. A unified release gate remains to be built.

### SDK audit findings

- [Amiga-specific SDK crate map](../docs/amiga-sdk-crate-map.md) assigns proposed L2 homes and L3 modules; new crates in that map are not implemented.
- [Exec foundation API proposal](../docs/exec-api-design.md) makes planned `amiga-exec` canonical for ports, signals, messages, tasks, memory, libraries, and devices. Current ownership still resides partly in `amiga-core` and partly in subsystem crates.
- [Native screen/window API proposal](../docs/display-screen-window-api.md) defines public/private ownership, event and refresh contracts for the planned `amiga-display` crate; no such crate exists yet.
- [Copper-first L2/L3 display API proposal](../docs/copper-api-design.md) and [OCS/ECS/AGA difference inventory](../docs/chipset-differences.md) are design only. Owned native screen, Copper, sprite, and blitter APIs, shared Chip RAM ownership, chipset-aware validation, and cross-subsystem qualification remain open.
- `amiga::Graphics` and `amiga::Intuition` now use the canonical `amiga-core::Library` guard for normal ownership, while L3 still registers raw bases for abnormal-exit cleanup. Other crates and whole-process cleanup policy still need native lifecycle tests.
- `amiga-core` keeps its `Port` wrapper private to I/O requests. `amiga_core::commodities::Broker` owns a raw `MsgPort` directly. A public typed port/signal primitive is needed before sharing event-loop plumbing.
- `Broker::next_event` calls `Wait` before checking queued messages. Returning one command can leave another queued while its signal bit has already been consumed, causing the next call to sleep. A native queued-message regression test must precede this fix; the current source probe checks registration and Ctrl-C only.
- Broker registration immediately activates, and the source guide says filter/hotkey object graphs require raw calls. PRD's inactive-build-activate and safe input-event requirements remain open.

## Requirements

| PRD requirement | Current Novus evidence | Remaining release gate |
| --- | --- | --- |
| FR-01 compiler/distribution | Separate macOS arm64 and Linux x86_64 Rust and LLVM binaries built natively; host names and staged Rust reinstall tested | Windows native build, reproducible packages, target runtime/stdlib, provenance/notices |
| FR-02 LLVM C/ASM/link | LLVM MC + M68k LLD + `llvm-amiga-hunk` build all nine starter types on Mac and Linux; Rust `std` Shell starter runs in FS-UAE. Five CPU names link C/assembly and Rust smokes on both hosts. | Tuned CPU models, hardware execution per CPU, CHIP/FAST, one installed CLI and remaining helper symbols |
| FR-03 NDK/licensing | `amiga-sys` and `ndkgen` imported; local NDK 3.2R4 generator ran; all 92 `amiga.lib`, `debug.lib`, and `ddebug.lib` functions link and pass stdcheck on Kickstart 2.04 to 3.2 (ddebug's parallel-port output is untested) | NDK capability/ABI parity audit, permission/replacement plan, pregenerated binding policy, license/SBOM review |
| FR-04 core safe SDK | L2/L3 crates imported; L3 Graphics and Intuition normal ownership moved to `amiga-core::Library`; M68k target check passes | Native lifecycle check, shared ports/signals, task affinity, cleanup and safety audit |
| FR-05 subsystems | Existing partial crates imported | Coverage matrix, supported OS versions, safe path and target tests per subsystem |
| FR-06 templates | `new-project.sh` scaffolds nine types; LLVM builders emit all nine. Safe `#[amiga_library]`, `#[amiga_device]`, `#[amiga_class]`, and `#[amiga_datatype]` macros generate drop-in resident files (class, datatype, and DTYP descriptor); `#[amiga_handler]` builds a handler with its `L:` file and `DEVS:DOSDrivers` mount file and icon; `#[arexx_host]` makes methods ARexx commands; `#[derive(ReadArgs, ToolTypes)]` reads Shell arguments or icon tool types, and `--workbench`/`--commodity` builds write the `.info` with the defaults; `sprite!`, `copper!`, `include_ilbm!`, and `chip!` build checked game data in a chip-RAM hunk. Native library/device/class/datatype/ROM/handler/ARexx/ReadArgs/game probes pass in FS-UAE. | Commodity lifecycle, a real 2.04 `Mount` of the DOSDrivers file, generated project matrix, Miggy1200 runs of the macro kinds, game API for chip data allocated at run time (`Vec<_, std::os::amigaos::memory::Chip>`) |
| FR-07 interop | Clang C calls M68k assembly, and assembly calls Clang C; resulting 68020 Hunk runs in vamos on Mac and links on Linux. Rust-to-assembly and Hunk relocation smokes pass. Rust indirect C pointer return now matches GCC's D0 and passes netdev TX on Miggy1200. Fork has M68k `asm!` register classes and an assembly-output test gated by `asm_experimental_arch`. | Rust/C/ASM all directions, native inline-assembly and `global_asm!` qualification, NDK vector/register/layout differential fixtures, stable ABI manifest/header generation |
| FR-08 CLI/Cargo | `amiga-link` now invokes LLVM MC, LLD, and Hunk writer; separate executable/resident build commands use packaged Rust/LLVM | Unified `novus` CLI, robust diagnostics and release packaging |
| FR-09 tests/deploy | vamos library clients and FS-UAE Shell, device, class, datatype, ROM, handler (Mount, Shell, `std::fs`, SHUTDOWN), ARexx host, ReadArgs (Workbench double-click included), and game probes pass; `smoke/test-sdk-typecheck.py` holds positive and negative compile cases per macro area; Mac/Linux build matrix passes | Commodity native checks, Miggy1200 suite, debug/deploy automation |
| FR-10 packaging | Source icon and datatype descriptor tooling inventoried | Installer/LHA integration and clean OS installation tests |
| FR-11 visual tools | No migrated implementation | Later phase |
| FR-12 docs | PRD and this audit stored; source guides imported | Clean-host quickstart, API/ABI guides, compatibility and migration docs |

## Shared library acceptance contract

`amiga::library::prelude::*` exposes `#[amiga_library(...)]`. The exact two-export `mathutils` module from the user builds and runs with `#![forbid(unsafe_code)]`: `add` and `multiply` vectors return expected values in vamos. Macro metadata drives ROMTag, AutoInit, and ordered vector trampolines. Exports take up to 14 integer arguments in named registers (`#[export(d0, a0)]`), may return nothing, and may be private; `per_opener = State` gives each `OpenLibrary` its own base and state. The build writes `.fd`, `.sfd`, clib, proto, GCC/Clang inline, and vbcc inline headers and an LVO lock (`NAME.lvo`); a checked-in lock makes moved, removed, inserted, or changed published functions a compile error. A clang C client of `library-opener-smoke` through its generated headers passes per-opener state, register arguments, open counts, expunge, and memory checks in FS-UAE on Kickstart 2.04 and 3.2. `amiga::device::prelude::*` exposes `#[amiga_device(...)]`: units with per-unit state and unit tasks, exclusive units, safe `&[u8]`/`&mut [u8]` payloads bounded by `io_Length`, quick I/O, `AbortIO`, `CMD_RESET/STOP/START/FLUSH`, and `NSCMD_DEVICEQUERY`; `deviceprobe` passes on Kickstart 2.04 and 3.2. Raw `amiga_core::resident` traits remain available for full lifecycle and I/O control. Pending: vbcc and GCC compiles of the generated headers (only Clang is verified), assembly include/LVO files, consumer Rust bindings, pointer and struct arguments, public base structures, and Miggy1200 runs.

The device macro currently replies when each handler returns. Miggy1200's
SANA-II network device retains read/write/event requests until hardware or
another command completes them, and wakes its unit worker from interrupts.
`amiga-sys` now generates raw SANA-II declarations from the NDK's separate
`SANA+RoadshowTCP-IP` include tree when installed. A safe control-only
Miggy1200 SANA-II client now owns request/reply resources, synchronous queries
and counters, and queued-event abort completion. It accepts only this known
driver: other SANA-II drivers may require copy callbacks at OpenDevice time.
Register-ABI packet callbacks and retained-request device support are still
missing, so this does not qualify the C network driver for replacement. Rust
NetDiag queried counters, aborted 32 queued events, and unloaded the device
on Miggy1200 without a Guru; the driver remains C. A generated-layout probe
also returned RC 0 on Miggy1200.
Miggy1200's native `netdev` v1 is a separate custom ABI, not an NDK header.
`amiga-sys` now bundles the BSD-3-Clause `devices/netdev.h` from A1200-ULX3S
commit `2570d852` (SHA-256
`9f68e2382e76af4aa6486f21d166b94f57003840b3d2427b357c34b8ae32ece6`)
and generates its raw types and constants. Its C packing assertions and
bindgen's Rust size/offset assertions compile for m68020; 37 generator tests
and the target `amiga-sys` check pass. A safe, no-std layout probe checked
key sizes, offsets, alignment, and command values on Miggy1200 and printed
`NETDEV_ABI_PASS`; it returned to Shell without a Guru. The ISO was ejected
and deleted with board settings unchanged. This does not open the device or
qualify packet handling. `amiga-core::netdev::NetDevControl` now owns a v1
control attachment with a tracked STOP/DETACH cleanup path, and `amiga` exposes
it without application unsafe code. The m68020 build and FS-UAE missing-device
path (RC 20) passed; Miggy1200 returned BUSY while its stack owned the interface.
After `RemoveNetInterface Miggy1200`, two consecutive control probes printed
`NETDEV_CONTROL_PASS`, including reopen after explicit close and reopen after
process-exit cleanup of a deliberately forgotten owner. `AddNetInterface`
restored the same DHCP interface, and `netinfo` showed it UP. The test ISO
SHA-256 was `8ca9039b9a37ed3123e12ebfe85cfdba4d3794774f77aadc481225d1d456f9f0`;
it was ejected and deleted with board settings unchanged. The control probe
Hunk was 7,352 bytes. Safe `link()` and `stats()` reads now reject closed
attachments. The 8,508-byte Hunk passed the m68020 build, FS-UAE
missing-device RC 20, and two consecutive Miggy1200 launches after interface
removal. The second launch checked exit cleanup again; `AddNetInterface` restored DHCP and
`netinfo` showed UP. ISO SHA-256 was
`29006da47b1f14ebf63150129a43a5dbbbaf26c17f51df4c9c958fc5118a2c4a`,
ejected and deleted with settings unchanged. It does not start packet delivery, own DMA buffers, or
qualify the Rust NetDevDiag port. The next step is safe callback and DMA-buffer
ownership across START, STOP, completion, and DETACH.
The safe device runtime needs deferred request ownership, completion and
abort coordination, interrupt wakeups, and per-opener state before this
production driver can move from C without raw hooks in application code.
The storage DMA controller has no hardware cancel; its device must keep the
request and buffer owned until DMA completes or a reset stops it. The current
synchronous macro cannot safely express that lifetime either.

## Rust standard library compatibility

Existing Rust APIs are the public interface where AmigaOS can preserve their behavior. Current native evidence:

Module-level inventory and unqualified surfaces: [`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md).

Upstream `coretests` builds and links as a 68020 Hunk after enabling
`compiler-builtins-mem`, adding the `strlen` runtime symbol, and correcting
pointer alignment fixtures and two `f128` math test gates. The Hunk writer now
splits large relocation tables into loader-friendly groups. Its release Hunk
lists 2,977 tests on FS-UAE 68040. The full run passed 2,725 with 0 failures;
5 were ignored and 247 `should_panic` tests were filtered because AmigaOS uses
panic-abort. M68k backend fixes addressed Unicode range comparison and narrow
checked-multiplication overflow found during this run. Panic tests remain open.

Upstream `std` internal unit Hunk (SHA-256
`8c652704e52c98862ad9edd89bafa44e571ff4016e7f0d6b13afdab71b711537`)
completed all 367 selected cases on FS-UAE 68020: 355 passed and 12 ignored;
11 `should_panic` cases were excluded under panic-abort. Each case ran in a
fresh Amiga process with AmigaOS `Echo`, `CD`, `Mount`, and Queue-Handler
staged. The previous run printed `ok` but could leave Shell waiting after a
test: the Hunk links two `std` copies, while startup held only one thread-entry
callback and one cleanup callback. Startup now dispatches each worker through
its owning `std` copy, stops all copies' threads before cleanup, and releases
their main-task state in reverse registration order. Full run returned to
Shell; focused `clone_while_reading` and packaged `stdcheck` also passed.
The newer TLS-broker Hunk covered 368 selected cases on FS-UAE 68020: 356
passed and 12 ignored across two runs. The first boot completed 273 cases
before Shell stopped launching the next; resuming that case in ten-test boot
batches completed the remaining 95. Long-boot stall remains unexplained; see
[`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md).
After the lock-backed `std::fs::Dir` change, a fresh 1,825,876-byte upstream
`std` unit Hunk (SHA-256
`ffdaf24f1818f9b8b56b8b4bbb5c610be83510f1f600a7c599dc7dffe8a3ec58`)
completed all 368 selected tests in one FS-UAE boot per CPU on 68020 and
68040: 356 passed, 12 ignored on each. Eleven `should_panic` cases remain
excluded under panic-abort. Its 108 filesystem cases also passed in separate
ten-test boot batches on both CPUs (107 passed, 1 ignored). An initial 68020
filesystem batch timed out once at `set_get_permissions_nofollows`; that test
passed alone, in a replayed batch, and in the full run. The intermittent
runner or emulator stall remains unexplained.
An isolated 68020 regression then exposed the same single-hook flaw in worker
`abort`: a worker from one linked `std` copy could enter another copy's thread
cleanup. Startup now asks each registered copy whether it owns the current
worker, and only that copy ends the worker. Amiga `Thread::join` also checks a
pending process exit after the worker finishes, before reading its missing join
value. The regression spawns a worker from the first copy, registers the second
copy, aborts from that worker, and verifies the child exits with code 20; it
passes on FS-UAE 68020 and returns to Shell. A fresh packaged `stdcheck` also
passes its default suite on FS-UAE 68020. Crash and abort paths on Miggy1200
remain unqualified with this change.

The later per-thread `timer.device` cache exposed a fresh linked-two-`std`
TLS/exit regression in the upstream unit Hunk: `bind_error` can print `ok`
without returning to Shell on FS-UAE 68020. This is an open runtime defect,
not an intentionally unsupported API. The function-level status inventory is
in [`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md#function-status-for-os-backed-apis).

M68k LLVM now maps binary128 intrinsics to `sqrtf128`, `rintf128`, and related
runtime symbols instead of long-double `*l` names. The expanded `stdcheck`
passes `f16` arithmetic and selected math plus `f128` arithmetic, square root,
rounding, fused multiply-add, and special values across FS-UAE CPU profiles.
Binary128 `sinf128` and `cosf128` now use full-precision range reduction and
polynomial kernels. Reference values for 0.5, 1,000,000, 2^100, 2^1000,
2^16000, and 2^16383 pass on FS-UAE 68020 and 68040. The new tests exposed
and fixed an LLVM M68k prologue bug that overwrote a live D0 argument during
stack realignment.
Binary128 `tanf128` shares the range reducer and uses a dedicated tangent
kernel. Six reference values and the rounded binary128 value of pi/2 pass
FS-UAE 68020 and 68040. Binary128 `expf128` now uses the FreeBSD ld128
range-reduction kernel and passes normal/subnormal and threshold probes on
FS-UAE 68020 and 68040. `expm1f128` now preserves small results through a
full-precision polynomial and passes native reference checks on both CPUs.
Binary128 `ln`, `ln_1p`, `log2`, and `log10` now share a full-precision
logarithm kernel and pass reference and special-value checks on FS-UAE 68020
and 68040. `log2` returns exact integer exponents for powers of two.
Binary128 `exp2` passes ten reference values, including subnormal and near
overflow outputs, plus special-value checks on FS-UAE 68020 and 68040.
Binary128 `sinh`, `cosh`, `tanh`, `asinh`, and `acosh` pass 21 mpmath reference
cases within 16 ULP plus special-value checks on CPU-selected FS-UAE
68020/30/40/60. Apollo 68080 links; native run remains open.
Binary128 `cbrt` and `hypot` pass 14 mpmath reference cases within 16 ULP
plus special-value checks on CPU-selected FS-UAE 68020/30/40/60.
Binary128 `powf` uses a Rust port of FreeBSD's binary128 kernel. One hundred
thirty-three mpmath reference values within 16 ULP and special cases pass
FS-UAE 68020/30/40/60. The 122 generated cases have a deterministic,
checked-in generator and fixed binary128 input/output bits.
Rust `atanh` now handles inputs adjacent to `-1` consistently in `f16`,
`f32`, `f64`, and `f128`. Three binary128 reference values and special cases
pass FS-UAE 68020/30/40/60.
Negative integer `powi` now preserves representable subnormal results where
intermediate positive powers overflow. Four-precision regression cases pass
CPU-selected FS-UAE 68020/30/40/60.
Fork-toolchain compiler-builtins `float_pow` host tests pass for f32/f64.
Other `f128` transcendental functions remain unqualified.
LLVM M68k now emits wide `mulu.l`/`muls.l` for 64-bit multiplication on
68020/30/40 and Apollo 68080. The 68000/68060 profiles retain `__muldi3`
because 68060 traps on the wide instruction. Runtime-sourced signed and
unsigned 64-bit cases pass FS-UAE 68020, 68030, 68040, and 68060.
LLVM M68k now selects 32-bit `DIVSL.L`/`DIVUL.L` for 68020+ quotient and
remainder, sharing one instruction when both are used. Codegen checks cover
68020/30/40/60/80 and a 68000 software fallback. Runtime sourced signed and
unsigned cases pass FS-UAE 68020, 68030, 68040, and 68060.
CPU selection currently changes integer instruction support. LLVM codegen
still calls floating-point helpers on M68040/M68060/M68080, but the Amiga
linker now dispatches `f32`/`f64` add/sub/mul/div and positive-normal `sqrt`
to an installed FPU, with software fallback for special values. Direct FPU
code is opt-in through `inline-fpu` and checked only on FS-UAE 68040; see
[`CPU_PROFILES.md`](CPU_PROFILES.md#inline-fpu-code-6804068060).
The rebuilt 68020 Hunk also passed the same complete suite on FS-UAE 68030:
2,725 passed, 0 failed, 5 ignored, and 247 filtered in 469.00 seconds.
True 68020 stress runs remain incomplete. The default emulator profile runs
68020 at real speed; later runs explicitly use the uncapped clock while
retaining the 68020 instruction set.

Upstream `alloctests` release Hunk lists 1,503 tests and benchmarks. Amiga
sort cases retain their test patterns with target-sized lengths. With 64 MiB
Fast RAM, FS-UAE 68040 passed 1,239 tests, ignored 144, and filtered 120
under the panic-abort harness. A failing 64-byte `ThinBox` alignment case
exposed Hunk loader alignment loss. The linker now moves only the data that
needs more than eight-byte alignment into a Hunk of its own, which startup
moves to its alignment in place. The alignment case passed FS-UAE
68020/30/40/60 under the earlier whole-image copy; `stdcheck` `core` checks
the in-place move. Rerunning the case under it, upstream `std` tests, and
Miggy1200 reruns remain open.
The separate upstream `alloc` unit Hunk (SHA-256
`f0b2c310e7205347bedcaa937913107d3356b3300a7567f00ae7648ecb4cc07d`)
passed FS-UAE 68020: 289 passed, 21 ignored, 28 filtered. The 1,503-case
integration Hunk is a separate build and needs its own 68020 result.

Upstream `std` integration tests now use a standalone manifest at
[`smoke/upstream-std-tests`](smoke/upstream-std-tests/Cargo.toml). FS-UAE 68040
passed 287 synchronization, 12 thread-local, 14 time, and 31 path cases;
time and path also passed on 68020. The time run caught an `Instant` underflow
on fresh boots; the Amiga backend now reserves representable time before boot.
The path run caught `PathBuf::push` inserting `/` after bare `SYS:` volume
prefixes; shared push logic now preserves Amiga volume syntax. Panic-abort
exclusions and the impractical `u32::MAX` reader-limit test are explicitly
ignored; full `std` API certification remains open.
FS-UAE 68020 additionally passed upstream `env` (6), `env_modify` (7 passed,
one platform ignore), `num` (25), `error` (14), `thread` (5), and bare
`create_dir_all` (1). `env::current_exe` failed in a libtest worker because
AmigaDOS did not provide that process with the main program directory. The
thread spawn now records the executable path before workers start; `env` passes
on 68020 and a separately built M68040-selected Hunk. Those two Hunks are
byte-identical, so this is functional coverage, not CPU tuning.
Eleven further upstream generic `std` integration targets passed all 18 cases
on FS-UAE 68020, covering clone, equality, sorting stability, sequence
comparison, unsized type names, volatile fat pointers, strings, enum
formatting, `SyncView`, and panic-safety trait bounds.
Upstream `process_spawning::issue_15149` passed FS-UAE 68020 and a
68040-selected build after `Command::env("PATH", ...)` began searching its
explicit semicolon-delimited path. The test copies its Hunk to a new drawer,
skips a missing first path entry, resolves a relative entry against
`Command::current_dir`, and launches the copy by bare name. Without
an explicit override, it repeats the launch using `std::env::PATH`. With
neither value, command search follows the Amiga Shell path.

| Rust API | AmigaOS mapping and status | Gap |
| --- | --- | --- |
| `std::env::{var, set_var, remove_var, vars_os}` | DOS `GetVar`/`SetVar`/`DeleteVar`; `vars_os` snapshots process local variables and reads global `ENV:` entries. Shared Rust change state makes set/remove visible to threads spawned before the change. Local values, Unicode conversion, removal, 300-byte values, cross-thread mutation, case-insensitive lookup, and enumeration pass FS-UAE and Miggy1200. Global enumeration now snapshots `ENV:` directory entries before calling `GetVar`; holding the directory iterator during `GetVar` caused a native `AN_BadFreeAddr` crash. A removed local variable now reveals a same-named global `ENV:` value in `var` and `vars_os`, including to a worker started while the local value existed. Focused regression failed before the fix and passes on Miggy1200 and FS-UAE. | DOS local variables in other worker processes are not updated by a Rust `set_var`; direct DOS callers in those workers may see their copied values. Broader global mutation and alternate-handler cases still need tests. |
| `std::env::{home_dir, split_paths, join_paths, temp_dir}` | `HOME` supplies `home_dir` when set. `split_paths` and `join_paths` round-trip a semicolon-delimited list; colon remains available for Amiga volume names. Empty components and Latin-1 names are preserved; embedded semicolons are rejected. `temp_dir` now checks the DOS assign/volume list before probing `T:`, then returns `RAM:` when `T:` is absent or inaccessible. Fresh FS-UAE runs passed temporary file write/read/remove and all eight `stdcheck` groups both without `T:` and with `T:` assigned to `RAM:`. Miggy1200 also passed all eight and returned to Shell without Guru. | Earlier `T:` metadata alone reported success despite no DOS assign or volume, causing a requester hang on the next access. AmigaDOS CLI uses a path list rather than an `ENV:PATH` string; these Rust functions do not modify Shell `Path` state. More edge cases need tests. |
| `std::path`, `std::env::current_exe` | Amiga target parses volume/assign prefixes, including `:` for the root of the current volume. `is_absolute`, `parent`, `file_name`, `strip_prefix`, `push`, and `absolute` pass FS-UAE and Miggy1200 checks for `SYS:` paths. `PathBuf::push` and `path::absolute` now preserve AmigaDOS leading `/` and `//` parent-drawer semantics; both failed before correction and pass FS-UAE and Miggy1200 file reads afterward. Empty-volume prefix parsing also failed before correction and passes FS-UAE and Miggy1200 native reads afterward. `current_exe` joins DOS `GetProgramDir` with program name for Shell launches; Workbench launches use the resolved WBArg path when `GetProgramDir` is absent. A failing Workbench regression passed after the fix in FS-UAE; focused Workbench protocol passed on Miggy1200 without Guru. | Resident `current_exe` behavior, unusual volume names, and broader path API differential tests remain. |
| `std::thread`, `std::sync`, TLS | DOS processes execute threads from shared program code. Spawn/join, named threads, mutex, condition variable, channels, rwlock, TLS, scoped threads, parking, and shutdown pass twelve `threadcheck` tests in FS-UAE and on Miggy1200. | Continue long stress and alternate-handler tests; spawned DOS processes have their own local variable lists. |
| `std::collections` | `HashMap` insert/remove/entry/drain, `BTreeMap` bounded/unbounded range, split/append/retain, `BTreeSet`, `HashSet` intersection, wrapped `VecDeque` contiguous/rotation/drain, and `BinaryHeap` pop/sorted conversion pass default `stdcheck` on FS-UAE and Miggy1200. The isolated 200-entry `BTreeMap::range(198..)` regression now passes on both. Two LLVM M68k codegen faults caused its prior panic and wrong result: a 32-bit memory move for a zero-extending 16-bit load, and a MOVEM merge that restored registers from mismatched stack slots. Both have focused LLVM regressions. [Expanded hardware evidence](../hardware-evidence/2026-11-29/README.md). | Other collection APIs and edge cases remain unqualified. |
| `std::backtrace::Backtrace` | `force_capture()` now scans the current task's bounded live stack for return addresses preceded by a call in the program's code hunk. Amiga `Display` and `Debug` show Hunk offsets for relocation-stable diagnosis; the direct formatter cut the probe Hunk by 37,444 bytes versus the generic formatter. Focused main-task and worker-task probes passed FS-UAE 68020/30/40/60 and Miggy1200; the default eight-group suite still passed both. | Since 2026-12-04 `panic = "unwind"` builds walk frames through unwind tables, and function names come from the `<program>.sym` file beside the program. In `panic = "abort"` builds stack scanning is best effort: frames can be missed or false positives reported. Source file names and lines are unavailable. The scan stops after 24 candidates or 32 KiB. |
| `std::simd` (unstable portable SIMD) | Runtime-sourced four-lane `u32` add, comparison mask and selection, plus four-lane `f32` multiply compile and pass FS-UAE 68020/30/40/60 and Miggy1200. Full default suite passes the same Hunk on FS-UAE 68020 and Miggy1200. The upstream `core_simd` suite passes on FS-UAE 68040 (27 test Hunks, 17,168 tests passed, 0 failed); see [`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md#final-toolchain-evidence-2026-12-05). | SIMD compiles to scalar code; there is no speedup. The suite has not run on 68020 or Miggy1200. |
| `std::future`, `std::task` | `stdcheck` polls `poll_fn` from `Pending` to `Ready` using `Context` and an `Arc<Wake>` Waker, checks `wake_by_ref`, clone, and consuming `wake`, then polls an `async` block awaiting `future::ready`. A pending async future drops its captured guard when cancelled. Full eight-group suite passes FS-UAE 68020/30/40/60 and Miggy1200 on the rebuilt Hunk. | Executor scheduling, more complex futures, and broader cancellation cases remain unqualified. |
| `std::process::{id, exit}` | `id()` returns the main DOS process identity, including when called from a Rust worker thread; native FS-UAE test passes. Exit code follows AmigaDOS return conventions. | Identity is a task address and cannot be assumed durable after exit. |
| `std::process::Command` | `spawn()` loads an executable with `LoadSeg` and launches it through `CreateNewProcTagList`, with `NP_ExitCode` completion, owned file handles, child cwd and `PROGDIR:`, repeatable `wait`, nonblocking `try_wait`, and parent-exit lifetime protection. `status()` uses the same path. Bare names follow Shell lookup order: resident segment, current directory, inherited CLI path, then `C:`. Resident use counts stay held through child exit; internal commands keep their fixed negative count. Rust worker processes use the main process's CLI path. `output()` captures stdout and stderr in a uniquely named temporary directory, reads them after child exit, and removes the files; the shared spawn path now honors default stream settings. `spawn()` also supports `Stdio::piped()` for all three child streams. Set-only `Command::env` overrides become child-local DOS variables before `RunCommand`; repeated keys follow AmigaDOS case-insensitive semantics and the parent environment stays unchanged. FS-UAE and Miggy1200 pass quoted arguments, redirected streams, child identity, missing-program errors, dropped children, four concurrent children, child cwd, Shell path lookup, a pure resident fixture and internal `Why`, output capture/repeat calls/piped-stdin EOF/cleanup, live pipes, and all eight default groups without Guru. Hardware caught and rejected an incorrect explicit-lock ownership change that FS-UAE did not expose. [Hardware evidence](../hardware-evidence/2026-11-29/README.md). | `output()` needs writable temporary storage and separate stderr capture needs AmigaDOS V47. Running-child `kill()` returns `Unsupported`; AmigaDOS has no force-exit primitive matching Rust's contract. `env_remove()` and `env_clear()` return specific `Unsupported` errors because global `ENV:` variables remain visible. Longer concurrent child stress, path-list mutation while workers run, and other handlers remain unqualified. |
| `std::fs`, `std::time`, `std::io::IsTerminal` | File creation, reading, seeking, metadata, directories, paths, copy, non-replacing rename, time, sleep, record locks, shared-offset `File::try_clone`, buffered `File::flush`, `File::set_len` truncation and extension, and terminal detection pass FS-UAE and Miggy1200 `stdcheck`. `Permissions::set_readonly` now toggles only AmigaDOS write protection and preserves delete protection; a regression failed before the fix and passes FS-UAE and Miggy1200 on the final Hunk. Self-copy regression passes both: `fs::copy(path, path)` returns an error and preserves source bytes. `SystemTime` supports pre-1970 values; its failing regression passed after the timestamp-origin fix in FS-UAE and Miggy1200. DateStamp conversion now subtracts `locale.library`'s signed GMT offset so Rust timestamps represent UTC; bare FS-UAE passes GMT fallback. With local AmigaOS 3.2 locale.library, its -300-minute branch and host UTC cross-check pass FS-UAE; requester suppression fixes an earlier hang in this boot. Positive offsets remain unqualified. Miggy1200 native run now passes all eight stdcheck groups with a -300-minute locale offset and returns to Shell without Guru; board clock was about 47 minutes behind host, so UTC was cross-checked against DOS DateStamp rather than host time. Evidence: [hardware-evidence/2026-11-29](../hardware-evidence/2026-11-29/README.md). `std::fs::copy` closes destination before setting permissions because Miggy1200 rejects metadata changes on an open handle. Access-time setters report `Unsupported`; durable `sync_all`/`sync_data` report `Unsupported` because DOS `Flush` does not guarantee durable media sync. `hard_link` and `soft_link` call DOS `MakeLink`; Miggy1200 filesystem supports both. `read_link` uses DOS `ReadLink` with parent lock and returns exact absolute or relative target on Miggy1200; FS-UAE host mount lacks soft-link support. `symlink_metadata` reads directory entry metadata instead of following links; `DirEntry::metadata()` now follows soft links while `DirEntry::file_type()` still reports link type, verified on Miggy1200. Nofollow setters reject links. Replacing rename reports `Unsupported` when DOS refuses it; previous fallback deleted target before renaming and could lose data. `create_new(true)` reports `AlreadyExists` for an existing file and `Unsupported` for a missing file; the previous existence check followed by `MODE_NEWFILE` could truncate a file created in the gap. `OpenOptions::append(true)` now returns `Unsupported` without opening or changing the file: simultaneous append writers lost data in FS-UAE, and cooperative DOS record locking returned `ERROR_RECORD_NOT_LOCKED` under contention. | Atomic append, replacement, and exclusive creation; broader edge cases and other filesystem handlers remain. `Instant::now()` uses timer.device `ReadEClock` with a 64-bit tick count and device frequency; the one-hour clock-correction regression passes in FS-UAE. `Instant::now()` now opens timer.device once per thread, reuses its base, and closes it through TLS destruction in that thread. Repeated 128-read and 40 worker-first checks pass FS-UAE 68020 and Miggy1200; clock-read latency remains unmeasured. If the device cannot be opened, it panics with a clear message because this API cannot return an error. Foreign Exec tasks use a scoped handle per read because they lack Rust TLS cleanup; a DOS `NP_Entry` task with 17 successive `Instant` reads passes FS-UAE 68020 and Miggy1200. Other foreign-task forms remain unqualified. AmigaDOS stores local timestamps without historic timezone data; conversion uses current locale offset. |
| `std::io::{BufReader, BufWriter}` | Small-capacity buffered writes and reads against a DOS file pass on FS-UAE and Miggy1200, including two newline-delimited records and EOF. | Other adapters, error paths, and concurrent streams need target tests. |
| `std` floating-point math | Runtime-sourced `f64::{sin, cos, sin_cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh, asinh, acosh, atanh, exp, exp2, exp_m1, ln, ln_1p, log2, log10, sqrt, cbrt, hypot, powf, mul_add, ceil, floor, trunc, round, fract, div_euclid, rem_euclid}` and 33 runtime-sourced `f32` operations covering trigonometry, hyperbolic functions, exponentials, logarithms, powers, roots, rounding, fused multiply-add, and Euclidean division pass on 68020 FS-UAE and Miggy1200. NaN, infinity, and negative-zero classification also pass. Both precisions now pass positive/negative `powi`, half-way rounding, signed-zero rounding, and domain/nonfinite checks on FS-UAE and Miggy1200; [hardware evidence](../hardware-evidence/2026-11-29/README.md). The current full `stdcheck` Hunk also passes FS-UAE under 68030, 68040, and 68060; an earlier 68080-selected binary passed a 68060 compatibility run before CPU-specific wide multiplication. Inputs for arithmetic derive from command-line argument count, preventing compile-time constant folding. | More special-value operations, rounding boundaries, remaining functions, real 68030/68040/68060/68080 hardware, and floating-point hardware modes remain unqualified. |
| `std::io::ErrorKind` | DOS error codes for task-table exhaustion, invalid stream names, excessive link depth, Ctrl-C break, and non-executable files map to Rust error kinds. Additional NDK codes for argument syntax, absent current directory, invalid lock, oversized comment, invalid Hunk, invalid resident library, unvalidated/non-DOS media, and record lock/unlock errors now map to `InvalidInput`, `NotFound`, or `InvalidData` as appropriate. `Error::is_interrupted()` now recognizes DOS `ERROR_BREAK` (304), so standard I/O retry logic sees it consistently with `ErrorKind::Interrupted`. Regressions failed before correction and pass in FS-UAE and Miggy1200. | Less common DOS error codes and handler-specific errors remain unqualified. |
| `std::net` | One IPv4 `std::net` API uses whichever `bsdsocket.library` is installed: FS-UAE bridge or Miggy1200 lwIP backed by `miggy1200netdev.device`. DNS, cross-thread TCP, UDP, options, timeouts, and nonblocking loopback pass on both. `std::net::hostname()` now calls the standard `gethostname` vector; its regression failed before implementation and passes on FS-UAE and Miggy1200. Missing library returns `Unsupported` in FS-UAE, including for hostname. Focused tests cover TCP `peek` without consuming bytes, connected UDP `peer_addr`/`send`/`recv`, TCP vectored I/O with an empty first buffer, and `BrokenPipe` after local TCP write shutdown. Vectored I/O and `BrokenPipe` regressions failed before backend fixes, then passed FS-UAE 68020/30/40/60, 68080-selected compatibility, and Miggy1200. Roadshow NDK errno definitions now also distinguish network-down, network-unreachable, and host-unreachable errors. Miggy1200 passed LAN TCP to SSH and UDP to DNS over Wi-Fi, with 0% packet loss in follow-up ping. A listener keeps its socket owned by one task for its lifetime because Miggy1200's pinned stack faults if a parked listener receives a connection. | IPv6 is unavailable in current Miggy1200 stack. Broader network behavior, alternate Amiga stacks/adapters, and long-running stress remain unqualified. |
| `amiga::net` compact sockets | Safe tracked TCP and UDP sockets use the installed `bsdsocket.library` without linking `std`. An A1200 `nslookup` port with `#![forbid(unsafe_code)]` and `no_std`/`alloc` shrank from 148,968 to 25,908 Hunk bytes. Miggy1200's bundled lwip-amiga stack passed UDP, TCP retry, NXDOMAIN, default DHCP DNS lookup, and Ctrl-C during a pending receive; FS-UAE passed basic CLI checks. | The port remains opt-in; extended resource stress, installer parity, and alternate socket providers need qualification. This compact path does not change `std::net` size or semantics. |
| `std::random::SystemRng` | Rust `SystemRng` opens optional `novusrng.library` automatically, calls its FillRandom vector, closes it, clears output on failure, and panics with a specific provider error. `HashMap` uses provider entropy when available and keeps an address-based fallback when absent or unavailable. FS-UAE confirms distinct missing-library and no-hardware messages; default collections pass. With matching ESP32 firmware flashed, Miggy1200 passed two sequential and four concurrent nonzero, distinct 640-byte fills, eight default groups, and network loopback; Shell returned without Guru. The same concurrent check passed after reboot with provider still installed in `LIBS:`. A separate four-thread stress gate passed 256 fills (65,536 bytes) plus the default suite. Firmware branch commits `12bfdd96`, `78cb6e04`, `3fefface`; host, ESP-IDF, and Amiga cross-build checks pass. Evidence: [`hardware-evidence/2026-11-28`](../hardware-evidence/2026-11-28/README.md). | Entropy quality and long-running stress remain unqualified. |
| `std::io::pipe` and child `Stdio::piped()` | Use AmigaDOS 47+ `PIPE:` Queue-Handler. Every Rust pipe write flushes its partial block so a one-byte read completes while writer stays open. FS-UAE and Miggy1200 pass blocking, clone EOF, 70 KB transfer, child stdin/stdout inheritance, piped child stdin, and 70 KB stdout plus 40 KB stderr capture. Missing handler returns an I/O error. [Hardware evidence](../hardware-evidence/2026-11-29/README.md). | Reader-close probes in FS-UAE returned `Ok(1)` with DOS `IoErr=0` and raised `SIGBREAKF_CTRL_C`, including from a worker task. That signal also represents user interruption and Rust thread shutdown, so it cannot reliably identify `BrokenPipe`. Callers must not rely on Unix `BrokenPipe` behavior. Older Queue-Handler versions remain unqualified. |

Unsupported AmigaOS operations now return specific causes through Rust `io::Error`: absent access/creation timestamps, non-atomic append, access-time changes, nofollow symlink setters, missing filesystem `ReadLink`, and per-child `Command::env_remove` and `env_clear` limitations. The error kinds remain `Unsupported`. Public API assertions for append, metadata times, access-time changes, nofollow symlink setters, and child environment removal and clearing passed FS-UAE and Miggy1200 default and command checks on the final Hunk; [native evidence](../hardware-evidence/2026-11-29/README.md). The missing-`ReadLink` handler path remains unqualified.

`fs::hard_link` now validates the destination before locking the source. A regression failed before the fix with AmigaDOS error 202 on subsequent source removal, then passed FS-UAE and Miggy1200 on the final Hunk; [native evidence](../hardware-evidence/2026-11-29/README.md). `read_link` likewise validates its name before locking its parent.

`std::env::var_os` now reads DOS variables above 64 KiB rather than reporting them absent. A direct 70,000-byte `SetVar` regression failed before the fix and passed FS-UAE and Miggy1200 afterward, including `vars_os` enumeration. `GetVar` sizing also follows the documented V36 return-length rule; a V36 OS run remains unqualified. [Native evidence](../hardware-evidence/2026-11-30/README.md).

`Command::env` now has a 70,000-byte child-local regression: the child reads the entire value through `env::var` and `vars_os`, while the parent's environment remains unchanged. Focused command and full checks pass FS-UAE and Miggy1200 on the current Hunk. [Native evidence](../hardware-evidence/2026-11-30/README.md).

One AmigaDOS variable-name check now serves `getenv`, `setenv`, `unsetenv`, and child `Command::env`. It rejects empty names, `=`, and `//`; NDK documents that `//` names can crash pre-V47 releases. Invalid child names return `InvalidInput` before launch. Focused command and full checks pass FS-UAE and Miggy1200. A public `env::set_var` invalid-name panic prints the specific cause, but the Amiga target aborts on panic, so the default suite does not deliberately trigger it. [Native evidence](../hardware-evidence/2026-11-30/README.md).

No separate Novus process or environment API is planned for behavior already covered by `std`.

The unstable `std::fs::Dir` backend now owns an AmigaDOS lock instead of a
saved path. `Dir::open` rejects a regular file, `try_clone` uses `DupLock`, and
relative operations temporarily install a duplicate as current directory and
restore the caller's directory. Directory write, append, create, and truncate
open modes return `Unsupported` with `AmigaOS: unimplemented` rustdoc; read
and traversal modes work. An expanded regression passes FS-UAE
68020/30/40/60 and Miggy1200; concurrent directory moves and alternate
handlers remain unqualified. Details: [`STDLIB_PORT_AUDIT.md`](STDLIB_PORT_AUDIT.md).

## Tests run on this snapshot

| Test | Result |
| --- | --- |
| `python3 toolchain/test_build_toolchain.py` | 3 passed, including staged reinstall replacing stale artifacts |
| `python3 toolchain/smoke/test-llvm-link.py toolchain/dist/aarch64-apple-darwin/llvm/bin` | Passed, 72-byte Hunk |
| `python3 toolchain/smoke/test-llvm-link.py toolchain/dist/aarch64-apple-darwin/llvm/bin --vamos` | Passed; 72-byte normal, 84-byte split BSS, and PC-relative BSS fallback run at 68020 |
| `python3 toolchain/smoke/test-rust-link.py` | Passed, 6,680-byte Hunk with binary128 C/Rust calls in both directions |
| `python3 toolchain/smoke/test-rust-link.py --vamos` | Passed in earlier run, exit 0 |
| Linux x86_64 `build-toolchain.py llvm` and `rust` on beast | Both passed; packaged LLVM reports `X86 M68k` |
| Fresh Linux x86_64 checkout after binary128 lowering | Full LLVM and Rust builds passed after tracking `libclang.map` and moving bootstrap settings into a tracked config. Binary128 `llc`/`FileCheck` passed; all five C/assembly and all five Rust CPU selections linked Amiga Hunks. Linux-built `stdcheck` passed its default suite on FS-UAE 68020. |
| Linux x86_64 LLVM and Rust Hunk smokes on beast | Passed, 72-byte assembly, 84-byte split BSS, PC-relative fallback, 76-byte Rust; vamos unavailable on beast |
| `test-clang-interop.py` on Mac (`--vamos`) and Linux | Passed: 144-byte 68020 Hunk, C-to-assembly and assembly-to-C calls; executed on Mac |
| `test-cpu-profiles.py` on Mac (`--vamos`) and Linux | Five Clang/MC profiles compiled and linked 144-byte Hunks on both; 68020/68040 executed in vamos on Mac; default soft float and no CAS macros checked; unsupported hard float rejected |
| `test-rust-link.py --cpu=M68020/30/40/60/80` on Mac and Linux | Five 6,680-byte Rust/C Hunks linked on both; 68020/68040 executed in `vamos` on Mac, including binary128 calls in both directions beyond `f64` precision. Isolated per-CPU build directories prevent stale CPU artifacts. |
| Full `stdcheck` CPU matrix on Mac | Five separate Rust target directories built an earlier 631,616-byte `stdcheck` Hunk with `-C target-cpu=M68020/30/40/60/80`. The 68020 binary passed FS-UAE and Miggy1200; 68030/68040/68060 binaries passed matching checked-in FS-UAE profiles; the 68080 binary passed FS-UAE 68060 compatibility mode. The same matrix passed focused network checks. Verbose Cargo trace confirms the 68040 flag reaches `rustc`. Those five earlier Hunks have identical SHA-256 `0794e8b306a146cd132335e560abc6113e8e1c2f2d513d6559964baa69721312`, so this does not qualify CPU-specific tuning or Apollo hardware. |
| `Command` argument edges | `stdcheck` verifies `arg` and `args` preserve empty arguments, semicolons, repeated spaces, UTF-8, wildcard characters, and quotes; newline-bearing arguments return `InvalidInput` with a specific cause. Focused and full checks passed FS-UAE 68020 and Miggy1200; hardware returned to Shell without Guru. Evidence: [`hardware-evidence/2026-11-30`](../hardware-evidence/2026-11-30/README.md). |
| `fs::copy` alias regression | Test now copies onto hard and soft links to source, requires an error and unchanged source bytes. Miggy1200 supported both link types and passed; FS-UAE passed its supported cases. Other file handlers may differ. |
| Fresh-target `stdcheck` after DOS-list `temp_dir` fix | Fresh Cargo target rebuilt Amiga `std`; bare FS-UAE selected `RAM:` and an isolated `Assign T: RAM:` boot selected `T:`. Both wrote/read/removed a temporary file and passed all eight runtime groups. Miggy1200 passed all eight and returned to Shell without Guru. Existing target directory reused a stale Nov27 `libstd` despite Nov28 source edits. Forked Cargo skipped source files for `-Z build-std` units; the compiler fix now retains those paths in dep-info. Direct Cargo rebuilt `std` after a source-only edit, rebuilt after revert, then completed unchanged build in 0.32 seconds. |
| Full FS-UAE suite after env shadow and cache fix | Passed graphics pixels through the safe `Canvas` facade, eight `stdcheck` groups, env shadow, twelve thread checks, Shell/Workbench launch, resident library/device, DOS handler, BOOPSI class, ROM resource, and crash report symbolization. The graphics probe now draws in its own window because the starter intentionally leaves optional drawing commented; updated probe also passed on Miggy1200 and returned to Shell without Guru. LLVM emits a host-only `.sym` sidecar from ELF function symbols; the executable Hunk remains unchanged. Both fresh and previously stale Cargo target directories passed after the project builders gained a Rust library source fingerprint. The fingerprint-rebuilt `stdcheck` passed all eight groups on Miggy1200 without Guru. Mac Rust package now embeds its own `library/` source; project builders reject a package that differs from the fork. Linux package still needs rebuilding with the updated installer. |
| `std::collections` native regression | Earlier 404,072-byte `stdcheck` Hunk passed eight default groups but `--novus-check btree-range` panicked. After both LLVM M68k fixes, fresh 404,040-byte Hunk passed the isolated regression and all eight default groups in FS-UAE and on Miggy1200; both hardware runs returned to Shell without Guru. Evidence: [`hardware-evidence/2026-11-28`](../hardware-evidence/2026-11-28/README.md). |
| Linux x86_64 `cargo test -p amiga-macros --tests --lib --offline` on beast (run under the crate's former name) | 3 passed with packaged Rust compiler |
| `cargo test --manifest-path toolchain/crates/Cargo.toml --target aarch64-apple-darwin -p amiga-macros --tests --lib --offline` (run under the crate's former name) | 3 passed with packaged Rust compiler, including unsafe-forbidden contract and invalid-export checks |
| `cargo check -p amiga --test library_definition --offline` from `toolchain/crates` | Passed for `m68020-unknown-amigaos` with local NDK 3.2R4 and packaged Rust compiler |
| `cargo check -p amiga --offline` after L2 library guard consolidation | Passed for `m68020-unknown-amigaos` with local NDK 3.2R4 |
| `cargo check -p amiga --tests --target aarch64-apple-darwin` | Fails: Amiga-only register names and 32-bit layout assertions on macOS host |
| `build-executable-llvm.py` on Mac and Linux | Shell, Workbench, commodity, and handler starters produce Hunk artifacts; Workbench/commodity produce icon, handler produces `.handler` copy |
| `test-resident-llvm.py --vamos` on Mac and Linux build run | Seven resident fixtures build; two library vector clients run in vamos on Mac; Linux artifact matrix passes |
| `test-cli-fsuae.py` on Mac | Rust `std` Shell starter prints expected output; `stdcheck` passes eight checks including cross-thread environment set/remove, long variables, access-time and durable-sync rejection, modification-time setting, shared-offset file cloning, file lock contention, non-following metadata, filesystem-dependent hard-link error handling, safe rejection of non-atomic replacement and append, terminal detection, DOS error mappings, missing pipe handler errors, and process identity; `threadcheck` passes twelve thread, synchronization, and exit checks. Separate `--package=stdcheck --mode=command` and `--mode=command-missing` pass `Command::status()` argument, stream redirection including separate stderr on DOS V47, cwd, exit-code, and missing-program checks. `--mode=output` passes captured stdout/stderr, repeat calls, explicit null stdout, piped-stdin EOF, 70 KB stdout plus 40 KB stderr, missing-program error, and temporary-file cleanup. `--mode=pipe-probe` passes Queue-Handler pipes, child inheritance, and `Stdio::piped()` with large dual-stream output. `--mode=spawn` and `--mode=spawn-detach` pass native child and parent-exit checks; `--mode=resident` passes a pure 68k resident command and internal `Why`. `--mode=network` passes with FS-UAE's bridge enabled; `--mode=network-absent` passes with it disabled. |
| O0 M68k/Hunk regression | `llvm-amiga-hunk` accepts the AmigaDOS segment header relocation at `_start - 4`; linker smoke checks it. M68k BTST immediate selection now passes machine verification for five CPU names and tests the correct high-half enum-tag bit. Fresh O0 BTreeMap bounded/unbounded range and full `stdcheck` eight-group Hunks pass FS-UAE and Miggy1200. O0 `SystemRng` check passes on Miggy1200. Each hardware run returned to Shell without Guru. Evidence: [`hardware-evidence/2026-11-28`](../hardware-evidence/2026-11-28/README.md). |
| Miggy1200 `stdcheck` and `threadcheck` native runs | Fresh Rust/LLVM `stdcheck` Hunk passed eight default checks, including Amiga volume paths, `current_exe` after directory change, exact absolute/relative soft-link targets, modification-time setting, DOS error mappings, buffered I/O with short reads and EOF, explicit pipe rejection, append rejection without data loss, and expanded floating-point cases. The earlier isolated spawn check failed gracefully with `Unsupported`; the 2026-11-29 native run above now passes. `Command::status()` passed. Fresh 171,488-byte `threadcheck` Hunk passed all twelve thread, synchronization, and exit checks in FS-UAE and on Miggy1200. Programs returned to Shell without Guru. Other file handlers and long concurrency stress remain unqualified. Evidence: [`hardware-evidence/2026-11-27`](../hardware-evidence/2026-11-27/README.md) and [`hardware-evidence/2026-11-28`](../hardware-evidence/2026-11-28/README.md). |
| Rust Hunk executable permission regression | 339,096-byte Rust/LLVM Hunk initially passed FS-UAE but Miggy1200 Shell reported `Unknown data type` from CD0: and RAM:. ISO comparison showed new files had mode 0644 while earlier working ISO used 0755. `amiga-link` now marks linked Hunks executable, and `build-executable-llvm.py` rejects nonexecutable output. Rebuilt Hunk bytes are identical, mode 0755; Miggy1200 passed all eight `stdcheck` checks, `Command::status`, and `hunkcheck` byte-for-byte FNV comparison. Isolated missing-command check still fails because Shell returns status 10 instead of Rust `NotFound`. Evidence: [`hardware-evidence/2026-11-27`](../hardware-evidence/2026-11-27/README.md). |
| Miggy1200 network native run | `stdcheck --novus-network-check` passed DNS, cross-thread TCP and UDP loopback; `--novus-network-peer 192.168.1.3` passed TCP SSH banner and UDP DNS response over Wi-Fi. C ping to host reported 237/237 replies after network run. The same `std::net` API was used in FS-UAE. |
| `test-resident-device-fsuae.py` on Mac | Raw and macro device OpenDevice, BeginIO, CloseDevice pass; BOOPSI class creation/method/disposal passes |
| `test-exec-probes-fsuae.py` on Mac | Rust `std` classprobe, ROM InitResident/OpenResource probe, and DOS handler packet probe pass |
| `amiga-link` host tests, macro contract tests, `test_new_project.py` | Pass; macro tests cover safe library/device exports and invalid declarations; scaffold test covers all nine starter kinds |

## Next scoped work

1. Audit `amiga-core` ownership, port, signal, and abnormal-exit behavior; record ABI/safety contracts before extracting canonical owners into `amiga-exec`. Use Commodities broker as first vertical migration, as PRD phase 1–2 requires.
2. Validate Workbench window/icon launch, commodity broker on full OS, and datatype recognition/object lifecycle; test generated project names, not only imported starters. Migrate remaining helper symbols when real callers need them.
3. Run all project types on Miggy1200 and CPU-specific hardware; preserve native crash reporting and size measurements. Expand stdlib coverage, starting with `std::process::Command`, pipes, and an Amiga-facing hardware entropy endpoint.

No NDK content or built artifacts should be published before redistribution review. No artifact or project type is certified by this audit.
