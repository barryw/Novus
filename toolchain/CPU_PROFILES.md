# M68k CPU profiles

Target ABI: `m68020-unknown-amigaos`. Select CPU with Clang `-mcpu=68020`,
`68030`, `68040`, or `68060`; with Rust use `-C target-cpu=M68020` through
`M68060`. Keep one ABI and one SDK across profiles.

Apollo 68080 support was removed on 2026-12-04: no emulator or board exists
to test it. LLVM, Clang, and Rust no longer accept `M68080` or `apollo-68080`.
Mentions of 68080, Apollo, or "five" CPU selections below are historical
evidence from before the removal.

The [processor difference inventory](../docs/cpu-differences.md) separates
instruction legality, FPU, caches/DMA, and MMU behavior and recommends 020
baseline, 030/040/060 compatibility, and deferred 080-specific optimization.

Planned build contract: default executable baseline is 68020; selecting a
higher `target-cpu` raises the minimum CPU for unguarded code. A portable 68020
binary may later contain selected CPU-specific routines, but only behind a
baseline-safe, once-per-process dispatch. Separate 68040 binaries remain a
simpler option. CPU and FPU detection are independent; neither a 68040 build
flag nor a 68040 runtime report proves hardware floating-point codegen.
Developers need not declare every system requirement when they intend to
interrogate hardware and adapt. See [PRD CPU policy](../docs/novus-prd.md#cpu-baseline-and-runtime-capabilities-planned).

Transparent backends keep ordinary Rust arithmetic and math APIs intact.
Current baseline floating-point operations call software-ABI helpers such as
`__addsf3` and `__muldf3`. The linker now dispatches `f32` and `f64`
add/sub/mul/div to FPU assembly when Exec reports an FPU, with software
fallback for special values. Direct FPU codegen is opt-in; see
[Inline FPU code](#inline-fpu-code-6804068060). Measured dispatch cost
remains open. A 68020 with an external FPU can use the hardware path;
a CPU report of 68040 alone cannot authorize one. Dispatch must use verified
instruction/FPU capabilities, not an ordinal CPU comparison. Hot loops may
need whole-function specialization rather than one indirect call per operation.

For runtime dispatch, safe `amiga::Exec` queries installed CPU and FPU classes
from Exec attention flags. They do not change the selected compilation target.
Exec's reported class may be
lower than the installed CPU: FS-UAE's 68060 profile reported M68040/None.
Runtime probes pass FS-UAE 68020/30/40/60 and Miggy1200; see
[native evidence](../hardware-evidence/2026-12-03/README.md).

| CPU | LLVM/Clang and Rust acceptance | Generated code validation | CPU tuning |
| --- | --- | --- | --- |
| 68020 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` passes FS-UAE and Miggy1200 | Hardware 64-bit product selected and checked on FS-UAE; no scheduling model |
| 68030 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; current CPU-selected full `stdcheck` passes FS-UAE 68030 | Hardware 64-bit product selected and checked on FS-UAE; native hardware remains unqualified |
| 68040 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; CPU-selected full `stdcheck` passes FS-UAE 68040 | Hardware 64-bit product selected and checked on FS-UAE; FPU codegen remains open |
| 68060 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; current CPU-selected full `stdcheck` passes FS-UAE 68060 | 64-bit product uses a libcall: hardware instruction traps on 68060; native hardware and FPU codegen remain unqualified |

The M68060 `u64` product still calls `__muldi3`, avoiding its trapping
32×32→64 instruction. CPU-selected `compiler-builtins` now provides a 94-byte
assembly helper using legal 16×16 and low-32 products; the previous Rust helper
was 144 bytes. The [400-product differential smoke](smoke/test-muldi3-68060.py)
passes under `vamos` 68040, which executes this instruction subset. The linked
M68060 `stdcheck` Hunk passes focused core and full suites on FS-UAE 68060.
Native 68060 timing and hardware execution remain unqualified.

LLVM M68k previously widened a volatile `u16` MMIO read to `move.l` when only
a bit was used. On Miggy1200 this read the adjacent mailbox index as part of
the status register and made Rust entropy calls falsely return busy. The
backend now zero-extends narrow bit-test operands, preserving the 16-bit
volatile load. A FileCheck regression verifies `move.w` for the affected case;
a fresh packaged Rust compiler emits `move.w` for the Rust reproducer. The
Rust entropy provider using ordinary `read_volatile::<u16>` passed five
consecutive Miggy1200 runs (6,400 bytes, RC 0, no Guru). The Wi-Fi controller
also builds with direct volatile accesses; its full hardware paths need their
own certification.

`amiga-link` replaces compiler-builtins' `__divdi3` and `__udivdi3` in executables
with `amiga-link/src/int-divide.s`. When the divisor fits 32 bits and the quotient's
magnitude is below 2^32, it uses the 64/32 `divu.l`; a `Fixed` (I16F16) divide is
3.0x faster at 14 MHz with chip RAM and 3.6x at 28 MHz with fast RAM on the
Miggy1200. Every other case, and every call on a 68060 (startup records
`AttnFlags` `AFF_68060`; the 68060 lacks the instruction), goes to compiler-builtins. Signed division never
uses the 64/32 `divs.l`: the Miggy1200's TG68K core leaves V clear on some
overflows (dividends near -2^63). `tests/divcheck` compares both routines with
compiler-builtins on 500,986 cases (passed on the Miggy1200 at both speeds).
Resident links keep compiler-builtins' divides.

All five profiles currently use `GenericM68kModel`. In the small
`cpu-profile.c` fixture, 68020 and 68080 output is identical. CPU acceptance
does **not** establish optimal code or instruction legality for every program.
The identical M68020 `coretests` Hunk ran one exact float-formatting case in
472.20 seconds under FS-UAE 68020, 12.71 seconds under FS-UAE 68040, and
356.16 seconds on Miggy1200. This compares emulator and hardware execution
of one binary; it is not a compiler CPU-tuning result. See
[native evidence](../hardware-evidence/2026-12-03/README.md).
Fresh `cli-stub` builds with `-C target-cpu=M68020` and `M68040` put the
selected CPU flag in the Cargo fingerprints for `core`, `std`, and the app.
Both 45,956-byte Hunks are byte-identical (SHA-256
`b2e971f9131cf17753e70d7cca544bcd4447016dad5766fdcdf433ac0cf366ff`)
and pass their matching FS-UAE CPU profiles. Thus profile selection reaches
the rebuilt standard library, but this fixture shows no 68040-specific code.
Current LLVM emits `__addsf3` for scalar `f32` addition and `__muldf3` for
scalar `f64` multiplication under M68040, M68060, and M68080, as under
M68020. The linker supplies software-ABI assembly bridges that use an
installed FPU for `f32`/`f64` add/sub/mul/div and positive-normal `sqrt`.
Direct FPU codegen exists only behind the opt-in `inline-fpu` feature
described below; selecting a CPU alone does not assert an installed FPU. A fresh
M68020 Hunk passed the full `stdcheck` suite on FS-UAE 68020/30/40/60 and
Miggy1200, including the FS-UAE 68040 FPU path and Miggy1200 software
fallback. Physical FPU
variants and performance remain unqualified; see
[hardware evidence](../hardware-evidence/2026-12-04/README.md).
LLVM M68k now selects two-byte `ADDQ`/`SUBQ` for 1–8 data-register operations
and small stack adjustments; the latter use address-register forms, which
leave CCR unchanged. Encoding, decoding, invalid-immediate, carry, and codegen
checks pass all 175 M68k LLVM tests, including selection under all five CPU
names. This optimization is common to all 68020+ CPUs, not CPU-specific tuning.
LLVM M68k encoded a 68020+ full-format `(bd,PC)`/`(bd,PC,Xn)` operand two bytes short (fixup relative to the bd field, not the extension word; `lea (1f,%pc)` gave bd=6 for 8, and ELF addends were 2 low). The encoder now adds 2 (`encodePCRelBD`), checked by MC and CodeGen lit tests. Compiler codegen never selects these forms; only parsed assembly was affected, and `resident/guard.rs` still uses its `move.l #2f` workaround. Not run on hardware.
LLVM M68k crashed with `Cannot select ... store ... M68kISD::WrapperPC` for a store, read-modify-write or atomic access to a symbol plus offset or index in the small code model (the default for `-code-model` outside Rust; also medium on 68020+). The matcher folded the (symbol,PC) base into ARID/ARII/AL, which the selector then rejected because the 68k has no PC-relative destination. The matcher now takes the symbol as a register (LEA) for those parents and folds the displacement or index on top; loads that PCD/PCI can encode keep `(sym+off,%pc)`. Rust uses static/large, whose output is unchanged. Checked by `CodeGen/M68k/CodeModel/Small/small-static-store-offset.ll`. Not run on hardware.
LLVM now selects one `BFFFO` for 32-bit `leading_zeros()` on 68020+ and keeps
the software lowering for 68000. GNU m68k assembler independently confirms the
`EDC1 0000` encoding for `bfffo %d1{0:32},%d0`. LLVM encoding, disassembly,
codegen, invalid-operand, and CPU gating checks pass in the 179-test M68k
suite. A freshly rebuilt 935,012-byte M68020 `stdcheck` Hunk passes zero and
nonzero inputs, the full suite on FS-UAE 68020 and Miggy1200, and focused
core checks using the same binary on FS-UAE 68030/40/60. This tests shared
instruction behavior, not distinct CPU tuning or Apollo hardware.
LLVM also selects `BFEXTU` for a 32-bit logical shift followed by a low,
contiguous mask when the field fits inside the source word. The middle-12-bit
fixture shrank from 16 to 10 bytes on M68020. The M68060 selection retains
shift and mask: [Motorola's M68060 timing tables](https://www.nxp.com/docs/en/data-sheet/MC68060UM.pdf)
specify six cycles for register `BFEXTU` but one cycle each for register
`LSR` and data-register `ANDI`. Encoding, decoding,
invalid-operand, CPU gating, and codegen checks pass for the new instruction.
Fresh `stdcheck` builds contain 69 `BFEXTU` instructions for M68020; the
M68060 build contains none. M68020/30/40/80 Hunks are byte-identical at
963,492 bytes (SHA-256
`e79bdd92462204cc8164b340fd44c81d33bb90f1c0e8ddca1808c02683344f75`);
the M68060 Hunk is 974,380 bytes (SHA-256
`844c4c54d89f9637d5a0d4a30fbc2d0563a4ea96dbf1b8d9eafdda2737fbb76a`).
Matching full suites pass FS-UAE 68020/30/40/60; the M68020 Hunk also passes
focused and full Miggy1200 runs without Guru. M68080 linked but lacks Apollo
runtime qualification. See [hardware evidence](../hardware-evidence/2026-12-03/README.md).
For 32-bit `trailing_zeros()`, M68k now computes
`32 - leading_zeros(~x & (x - 1))`. The mask is all ones when `x` is zero, so
the result remains 32 without a branch. LLVM's cost hook prevents its generic
pre-codegen pass from restoring a zero check. Codegen checks pass on all five
68020+ selections; 68000 keeps software lowering. The rebuilt `stdcheck`
passes zero and nonzero cases on FS-UAE 68020/30/40/60. The later 935,780-byte
Hunk includes this lowering and passed Miggy1200's full suite.
For 8- and 16-bit zero counts, M68k now widens leading counts to 32-bit
`BFFFO`, and computes trailing counts from a width-bit mask before widening.
Zero stays defined without branching. On the same IR fixture under M68020,
`leading_zeros` shrank from 28/39 to 4 instructions for i8/i16, and
`trailing_zeros` from 23/26 to 9. Codegen checks pass on all five 68020+
selections with a 68000 software fallback. Exhaustive 8- and 16-bit reference
checks passed. Fresh `stdcheck` (935,780 bytes, SHA-256
`5482356a5fe2d3c4b1f64cf692d819243a2daddf13c5d2759a8b5bd2384d48a7`)
passes zero and nonzero edge cases on FS-UAE 68020/30/40/60, with its full
eight-group suite passing on 68020 and Miggy1200. The hardware run used
`CD0:stdcheck one "two words"`, reported `PASS 8 runtime checks`, and returned
to Shell without Guru; see [`hardware-evidence/2026-12-02`](../hardware-evidence/2026-12-02/README.md).
Before the small-count change, upstream `coretests` passed 2,725 tests
(5 ignored) on FS-UAE 68040; its 45-case `num::u32` group passed on 68020
and 68040. With the small-count backend, fresh `coretests` passed 2,725
tests (5 ignored) on 68040, plus 45/45 `num::u8` and 45/45 `num::u16` on
68020; the latter needed two boots after a Shell stall. Fresh upstream `std`
unit tests passed 355 cases (12 ignored) on both 68020 and 68040 in one
boot per CPU. The 68020 test runs used a 600-second per-case timeout.
The freshly built `stdcheck` Hunk shrank from 969,844 to 947,724 bytes in the
same target build tree, and its ELF contains 5,750 quick instructions versus
none in the prior ELF. The builds straddle an allocator feature-gate change;
22,120 bytes is the observed net decrease, not an isolated instruction-saving
measurement. The changed Hunk passed its default eight-group
`stdcheck` suite on FS-UAE 68020/30/40/60; fresh `threadcheck` passed its 13
checks on FS-UAE 68020.
Both changed Hunks also passed on Miggy1200; see
[`2026-12-02` hardware evidence](../hardware-evidence/2026-12-02/README.md).
A current M68020-built `coretests` Hunk passed all 2,725 runnable upstream
core tests on FS-UAE 68030 (5 ignored, 247 panic-abort cases filtered). This
tests emulator compatibility, not M68030-specific instruction selection.
On true FS-UAE 68020 with an uncapped clock, an earlier full attempt reached
`slice::brute_force_rotate_test_0` before a 4,800-second suite limit, with no
reported test failure. The later 3,459,492-byte M68020 Hunk (SHA-256
`9a438ea2fa01e87a001c7a7061d7158b4736886c3d06b16dfe81269ada16cb39`)
passed its full selected suite in one FS-UAE 68020 boot: 2,725 passed,
0 failed, 5 ignored, 247 panic-abort cases filtered, in 6,924.58 seconds.
A current upstream `std` unit Hunk also passed 355 selected tests with
12 ignored on FS-UAE 68020. These results establish functional coverage for
their selected cases, not CPU-specific optimization.
An expanded `stdcheck` with `f16` math and `f128` arithmetic, square root, and
rounding also passed full FS-UAE runs after separate M68020, M68030, M68040,
and M68060 selections. Earlier M68080-selected code passed FS-UAE 68060
compatibility mode before 68080 wide multiplication was enabled. Current
M68080-selected code must run on Apollo hardware, not a 68060 compatibility
profile. These checks do not establish CPU-specific speed or Apollo behavior.
LLVM now selects 32-bit `DIVSL.L`/`DIVUL.L` for quotient and remainder on all
68020+ profiles, sharing one instruction when both results are used. Assembler
encoding, disassembly, and codegen checks cover all five selections; runtime
sourced signed and unsigned cases pass the full `stdcheck` suite under matching
FS-UAE 68020/30/40/60 profiles. Apollo 68080 remains untested on hardware.
Clang and Rust also link binary128 calls in both directions on all five CPU
selections. The 68020 and 68040 Hunks pass under `vamos` with a value beyond `f64`
precision. This checks one ABI path, not CPU tuning or complete binary128 math.
The M68k backend now lowers 32-bit `swap_bytes()` to two `ror.w #8` instructions
and one `swap`, replacing spills and several logical operations. Clang emits
the three-instruction sequence for all five profiles; C/assembly return-value
fixtures pass under `vamos` for 68020 and 68040. This is a shared 68k
optimization, not CPU-specific tuning. A Rust `no_std` `u32::swap_bytes()`
return-value smoke also links for all five selections and passes under
`vamos` for 68020 and 68040.
Halfword rotation by 16 bits also selects one `swap` instead of loading a
count register and rotating. C and Rust return-value smokes cover it on
68020 and 68040; all five CPU selections link.
Fresh M68020- and M68040-selected `stdcheck` builds including both rotate
directions are byte-identical at 671,216 bytes. Default and network checks pass
on their matching FS-UAE CPU profiles. This still does not show distinct
M68040 scheduling or instruction selection.
Earlier full `stdcheck` builds that set only
`CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS` were masked by the build
helper's unconditional `RUSTFLAGS`: Cargo uses the global value first. Those
runtime matrices establish emulator compatibility, not CPU-selected `std`
codegen. The helper now preserves target-specific flags; verbose Cargo output
confirms `-C target-cpu=M68040` reaches `rustc`. Fresh M68020- and
M68040-selected `stdcheck` Hunks are still byte-identical (641,504 bytes;
SHA-256 `80733d5bdc2fd043437f14a36ee49271d98125d92a6545d65faf50cc764c9c50`).
The M68040 Hunk passed all eight `stdcheck` groups on FS-UAE 68040. This
establishes flag forwarding and functional compatibility, not CPU-specific
optimization. Newly built upstream `env` integration Hunks are also
byte-identical (678,804 bytes) across M68020 and M68040, while both pass all
six tests on their matching FS-UAE profiles.
Current upstream `process_spawning` Hunks are likewise byte-identical
(686,440 bytes) across M68020 and M68040; both pass native FS-UAE runs.
The FS-UAE harness loads checked-in
profiles from [`smoke/fsuae-profiles`](smoke/fsuae-profiles)
through `NOVUS_CPU=68020|68030|68040|68060`. It adds the disposable drive,
Kickstart path, and mode-specific settings at runtime. FS-UAE has no 68080
CPU profile. Earlier 68080 compatibility runs used a 68060 profile; current
68080 binaries may contain instructions absent from 68060.

Earlier socket-error `stdcheck` builds also used target-specific flags while
the cache helper set global `RUSTFLAGS`; their identical 631,616-byte Hunks
do not prove CPU selection. Full eight-group `stdcheck` passed FS-UAE on 68020,
68030, 68040, and 68060 CPUs; the Hunk also passed on FS-UAE 68060 compatibility
mode for Apollo. Focused network checks, including TCP peek, vectored I/O with an empty
first buffer, connected UDP send/receive, and `BrokenPipe` after shutdown,
also pass all four profiles. Miggy1200 passed focused network and full default
checks on the same baseline Hunk. CPU-specific tuning and real
68030/68040/68060/68080 hardware remain unqualified.

The later 638,012-byte backtrace `stdcheck` Hunk (SHA-256
`7079965ae42893fb9deadea4b88931c102b501a119c619ad5d54f6185d6f01fe`)
passed focused main-task and worker-task backtrace checks on FS-UAE
68020/68030/68040/68060 profiles and Miggy1200. Its full eight-group suite
passed FS-UAE 68020 and Miggy1200. These runs used one M68020-selected Hunk;
they do not establish CPU-specific code generation for the other profiles.

The [Apollo core documentation](https://wiki.apollo-computer.com/doku.php?id=apollo_core:start)
describes AMMX and a distinct 68080 implementation; its instructions and
timings need their own lowering, scheduling, tests, and hardware measurements.

AmigaOS C defaults to software floating point and `+no-cas` on every CPU.

After the process-wide TLS fix and the `set_linger` rustdoc update, fresh
CPU-selected `stdcheck` builds produced these Hunks:

| `-C target-cpu` | Hunk bytes | SHA-256 | Current native result |
| --- | ---: | --- | --- |
| `M68020` | 945,076 | `13b7ee6196ff0012b7ab7c8522047b55f6123e8b8e61f42dfbf2a371f1156693` | Full eight-group suite passed FS-UAE 68020 and Miggy1200. |
| `M68030` | 945,076 | Same as M68020 | Full suite and network mode passed FS-UAE 68030. |
| `M68040` | 945,076 | Same as M68020 | Full suite and network mode passed FS-UAE 68040. |
| `M68060` | 955,548 | `e23bd099ed61ccb4926baf088e00f6250e0d222cc6553e0c3ae2dd6fcbbe70e6` | Full suite and network mode passed FS-UAE 68060. |

The M68060 Hunk is 10,472 bytes larger than M68020. ELF `.text` grew 8,044
bytes; `sqrtf128`, `__divtf3`, float formatting, and `__multf3` account for
large symbol-size increases. This is an optimization gap, not evidence of a
functional failure. Byte-identical M68020/30/40/80 Hunks show that this
fixture does not exercise a CPU-specific codegen win for those profiles.
These runs establish functional compatibility on the listed emulator CPUs;
they do not establish optimal code or native 68030/40/60/80 hardware behavior.

After replacing the path-based `std::fs::Dir` backend with an AmigaDOS lock,
the expanded full `stdcheck` suite passed matching FS-UAE 68020/30/40/60
profiles. The final Hunk passed Miggy1200 68020 as recorded in
[`hardware-evidence/2026-12-02`](../hardware-evidence/2026-12-02/README.md).
CPU-selected Hunks are 959,772 bytes for
M68020/30/40/80 (SHA-256
`402f3944943990acff280b9d2b78aa0368ee56b46994ac4d426967d4385f690c`)
and 970,244 bytes for M68060 (SHA-256
`a65ff3c94717cf094498d09fefbee26abc007f13525313cb8d14a340d86e80c1`).
M68080 links but has no Apollo runtime result. Byte identity for 020/030/040/080
and the unchanged 10,472-byte 060 increase preserve the CPU tuning gap.

Explicit Clang `-mhard-float`/`-m68881` now fail: current M68k backend still
lowers double addition to `__adddf3` even with those flags, so advertising
hardware FP would be false. Rust's raw FPU target features need the same
codegen audit before they become supported profile options. Do not infer that
68040/68060/Apollo FPU support is optimized from CPU selection alone.

The M68060 soft-float feature list previously removed the M68060 integer ISA
feature as a side effect of disabling 68881/68882 support. Clang then emitted
the two-register `MULU.L` form for a 64-bit product, which traps on M68060.
The LLVM and Rust CPU ISA feature graphs now keep integer CPU class independent
of FPU support; wide multiplication and division share an instruction legality
predicate. The Clang CPU profile smoke test and LLVM IR regression require
`__muldi3` on soft-float M68060 and retain hardware wide multiplication on
M68020/30/40/80. Rust smoke checks that disabling 68881/68882 leaves
`isa-68060` enabled. A fresh M68060 soft-float `stdcheck` Hunk is 11,400 bytes
larger than M68020, calls `__muldi3` for 64-bit multiplication, and passes its
full eight-group suite on FS-UAE 68060. The M68020 Hunk passes the full suite
on FS-UAE 68020 and Miggy1200 without Guru; see
[hardware evidence](../hardware-evidence/2026-12-03/README.md). Physical
M68060 and Apollo runtime behavior remain unqualified.

Fresh `stdcheck` directly exercises `memcpy`, `memmove`, and `memset` with an
independent byte oracle. CPU-selected Hunks pass that check and all eight
runtime groups on matching FS-UAE 68020/30/40/60 profiles. The M68020 Hunk
also passes Miggy1200. Linked M68040/60/80 `memcpy` contains `MOVE16`; M68020
does not. M68080 links but lacks Apollo execution. FS-UAE's 68060 setting
reports M68040 inside guest, so physical 68060 instruction behavior and speed
remain unqualified. See [board evidence](../hardware-evidence/2026-12-04/README.md).

Acceptance gates before calling any profile tuned or certified:

1. Check instruction legality and ABI through differential C/Rust/assembly
   fixtures, including floating point, atomics, alignment, calls, and returns.
2. Add CPU-specific instruction selection and scheduling where measured wins
   justify them; compare size and cycles against equivalent C.
3. Execute generated programs on each real CPU. Track crashes and
   diagnostics as release failures.

Run current host smoke matrix with `smoke/test-cpu-profiles.py` and
`smoke/test-rust-link.py --cpu=M680XX` using host `dist/<host>` binaries.

## Inline FPU code (68040/68060)

`-Ctarget-cpu=M68040 -Ctarget-feature=+inline-fpu` (or `M68060`) makes LLVM
emit FPU instructions for `f32` and `f64` instead of calling the soft-float
helpers. It is off by default, and the feature does nothing below 68040:
those CPUs keep the helper calls, which already use an installed FPU at run
time. `inline-fpu` is an unstable Rust target feature (`m68k_target_feature`).

A program built this way requires the FPU. `std` startup checks Exec's
`AFF_FPU40` flag first and, without it, prints `This program needs a
68040/68060 with FPU (built with inline-fpu).` and exits with code 20
instead of taking a Line-F trap.

Inlined: add, subtract, multiply, divide, and square root (the `FSxxx` and
`FDxxx` forms, so results round to the operand type), loads and stores,
`f32`/`f64` conversion, signed integer to float, comparisons, selects and
branches (`FCMP`/`FTST` with `FBcc`), and constants.

Still helper calls or integer bit operations: negate, absolute value,
`copysign`, float to integer, unsigned integer to float, remainder,
`mul_add`, every `libm` function, and all `f16`, `f80`, and `f128`
arithmetic.

The calling convention does not change. Floats are passed and returned as
integers, exactly as in soft-float code, so `inline-fpu` objects link with
default ones and with C. Only FP0 and FP1 are allocated; both are scratch in
the GCC and SAS/C conventions, so no FPU register needs saving across calls
or restoring by the unwinder.

Open gap: `amiga-sys` calls library vectors from inline assembly, which
cannot name FP0 or FP1 as clobbered (`rustc` has no m68k FPU register class).
The IEEE math libraries use those registers on a machine with an FPU.
Whether LLVM can keep a value live in FP0 or FP1 across such a block has not
been checked, so `inline-fpu` together with `amiga-sys` calls is unverified.

Known differences from soft-float results: the FPU quiets signaling NaNs and
does not preserve NaN payloads the way the helpers do.

Evidence, 2026-12-05, FS-UAE 68040 only:

- LLVM tests `llvm/test/CodeGen/M68k/InlineFPU` (7 files) and
  `llvm/test/MC/M68k/InlineFPU` (2 files) pass, as do the other 190
  `CodeGen/M68k` and `MC/M68k` tests. They were run with a small RUN-line
  script because this build tree has no configured `lit` site.
- With the feature off, `llc` output for 776 CodeGen and 388 MC test inputs
  is identical before and after the backend change.
- The `inline-fpu` `stdcheck` (1,102,220 bytes, SHA-256
  `a551016f82c77c6da6728f1b3197729d6391bc37afa1774363f233b6623ef758`) passes
  default, core, simd, memory, and its own `fpu` mode.
- `coretests` built with the feature: 2,989 passed, 8 failed, 2 ignored. All
  eight failures compare two equal infinities and get "not equal". FS-UAE
  3.1.66 emulates `FCMP` as a subtraction (`src/fpp.cpp`, `case 0x38`);
  infinity minus infinity is NaN, so it reports unordered where the 68040
  manual specifies equal. Later UAE cores special-case this. Programs built
  with `inline-fpu` will show the same fault under FS-UAE 3.1.
- A Mandelbrot loop in `f64` ran 5 times faster than the soft-float
  build (48 ms against 240 ms) with identical results. That is emulator time, not a hardware
  measurement.
- On the FS-UAE 68020 profile and on Miggy1200 (no FPU) the program prints
  the message above and exits with code 20.

Open defect, 2026-12-06: with FS-UAE warp mode on (`NOVUS_WARP=1`) the
`inline-fpu` `stdcheck` default mode fails in `fpu_arithmetic_differential`
in about six runs of ten. The FPU result is right; the soft-float reference
(`__novus_*_soft`, `amiga-link/src/float-fpu.s` and `compiler-builtins`)
returns a wrong value for some infinity, NaN, and overflow inputs. Without
warp, 0 of 6 runs fail, and `--novus-check fpu` passed 8 of 8. The binary
committed on 2026-12-05 behaves the same, so the fault predates the 2.04
work. Cause not found: it may be the emulator or a timing-dependent fault in
the runtime. Certification runs use the 68040 profile without warp.

Not established: any result on a real 68040 or 68060, including the
infinity comparison; 68060 behavior at all (FS-UAE's 68060 profile presents
a 68040 without FPU to the guest); real speed.
