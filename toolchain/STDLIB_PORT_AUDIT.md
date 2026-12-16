# Amiga Rust standard library port audit

M68k C pointer returns now use D0, matching GCC Amiga C, while Rust's fast
calling convention retains A0. An indirect `ndo_DmaAlloc` call exposed the
mismatch: Rust read A0, then an invalid free caused a Guru. LLVM codegen
checks cover direct and indirect C pointer returns and fast pointer returns;
GCC and Clang assembly agree. After rebuilding compiler and Rust Hunk,
Miggy1200 ran packaged C and safe Rust netdev TX diagnostics back to back:
both reported 32 STOP cookies without Guru. FS-UAE's absent-device path
returned RC 20. Final Rust Hunk is 14,916 bytes versus 61,372 bytes for
packaged C, but the diagnostics do not cover identical checks and no matched
speed benchmark exists. See A1200 `amiga/network/rust-netdev-diag/README.md`
for ISO hash and scope.

Compact SDK telemetry check: the opt-in A1200 `MiggyStats` port uses safe
deadline renewal, Chip/Fast RAM snapshot, and DOS delay. Seven packets passed
on Miggy1200; Ctrl-C returned to Shell without Guru. Its 12,612-byte Hunk is
12.8% larger than optimized native C. Packet intervals measure scheduled
cadence, not CPU throughput. See the A1200 repository's
`docs/miggy-stats-size-performance.md` for evidence and remaining gates.

Out of scope by decision, 2026-12-04: Apollo 68080 (no way to test; compiler
support removed) and IPv6 sockets (IPv4 only; IPv6 calls return
`Unsupported`). Mentions of 68080 or Apollo below are historical evidence.

Working inventory for `m68020-unknown-amigaos`. Source of public modules:
[`rust/library/std/src/lib.rs`](rust/library/std/src/lib.rs). Platform dispatch:
[`rust/library/std/src/sys`](rust/library/std/src/sys). This inventory records
what the current target builds and tests; it is not full API certification.
Detailed native results and known limits live in
[`PRD_COVERAGE.md`](PRD_COVERAGE.md).

`f32` addition, subtraction, multiplication, and division now use the same
software ABI with runtime FPU dispatch for normal finite operands and normal
finite results. The assembly helper sets FPCR to nearest, single-precision
rounding for the operation, restores FPCR/FPSR, and uses the original software
helper for special values. A fresh M68020 `stdcheck` Hunk compared 6,340
operand pairs per operation against software result bits and passed its full
eight-group suite on FS-UAE 68020/30/40/60 and Miggy1200. These FS-UAE
profiles ran the same M68020 Hunk. FS-UAE 68040
reports an integrated FPU; Miggy1200 checks the no-FPU fallback. Physical
68881/68882, 68060 FPU, and Apollo behavior and speed remain unverified.
See [hardware evidence](../hardware-evidence/2026-12-04/README.md).

`f64` add/subtract/multiply/divide now follow the same ABI and capability
dispatch. The FPU helper selects nearest, double-precision FPCR rounding,
restores FPCR/FPSR, and falls back to software for non-normal operands or
results. A fresh M68020 Hunk compared 3,241 input pairs per operation bitwise
against software and passed all eight `stdcheck` groups on FS-UAE
68020/30/40/60 and Miggy1200. These profiles used one M68020 Hunk: FS-UAE
68040 tested the FPU path, while Miggy1200 tested fallback. Physical FPU
variants and speed remain unverified. A no-float `cli-stub` links without
any `f32` or `f64` helper symbols and passes FS-UAE 68020.
Fresh upstream `coretests` also passed all 378 selected `num::floats` cases
on FS-UAE 68020/40 and Miggy1200; 2,599 other tests were filtered by the
focused invocation.

`f32::sqrt` and `f64::sqrt` now use `FSQRT.X` for positive normal inputs
when Exec reports an FPU, with original libm behavior retained for special
inputs and no-FPU systems. The same M68020 Hunk compared 6,340 `f32` and
3,241 `f64` results bitwise against software and passed all eight `stdcheck`
groups on FS-UAE 68020/30/40/60 and Miggy1200. FS-UAE 68040 exercised the
hardware path; Miggy1200 exercised fallback. See
[hardware evidence](../hardware-evidence/2026-12-04/README.md). Physical
FPU variants and performance remain unverified.

Fresh upstream `coretests` rebuilt from the final square-root source passed
all 378 selected `num::floats` cases on FS-UAE 68020/40 and Miggy1200; 2,599
other cases were filtered. Its exact Hunk hash and board screenshot are in
[hardware evidence](../hardware-evidence/2026-12-04/README.md).

M68020+ `compiler_builtins` now uses native `memcpy`, `memmove`, and `memset`
with weak symbols, preserving application overrides. A byte-loop differential
Hunk checks zero lengths, unaligned pointers, overlap, full-buffer guards, and
return pointers for all five CPU selections under Vamos. Fresh M68020
`stdcheck` shrank from 993,452 to 991,580 bytes (SHA-256
`b6c1996cffabf047285925c8cc8a52988027d5c4c8ebbeaff4638e2a741f3af6`)
and passed all eight groups on FS-UAE 68020 and Miggy1200. A separately
M68060-selected Hunk passed all eight groups on FS-UAE 68060. The weak-symbol
change produced a byte-identical M68020 Hunk after hardware qualification.
The differential vectors have not run on physical M68060 or Apollo 68080;
physical copy throughput across memory types has not been benchmarked. See
[`test-mem68k.py`](smoke/test-mem68k.py) and
[hardware evidence](../hardware-evidence/2026-12-03/README.md).

M68040, M68060, and M68080 selections now use `MOVE16` for copies of at least
64 bytes when source and destination have the same 16-byte alignment; a byte
prefix aligns both, and other copies retain longword moves. LLVM's M68k MC now
assembles and disassembles this instruction with a 68040 feature gate. The
expanded differential Hunk passed all five CPU selections under Vamos and
matching FS-UAE 68020/30/40/60 profiles. Fresh M68040 `stdcheck` (991,644
bytes, SHA-256 `6fbe27b8d002b370b198232689bfff84225b9dd4597bd6d4483b6f91db932303`)
and M68060 `stdcheck` (1,003,116 bytes, SHA-256
`0f7b951c0c461937502753b7acca3a1c5a4158b3f717650f6137410e9b65ab06`)
passed all eight groups on matching FS-UAE profiles. M68020 rebuilt byte for
byte as the Miggy1200-qualified Hunk above. An aligned 1,024-byte copy loop
ran faster under Vamos with `MOVE16`; physical 68040/68060 throughput and
Apollo behavior remain unmeasured. The [Motorola instruction reference](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf#page=230)
specifies aligned 16-byte lines for the original instruction.

`stdcheck` now checks `memcpy`, `memmove`, and `memset` directly for 17 lengths
from zero through 80 bytes, every source and destination offset from 0 to 15,
overlap in both directions, fill-byte truncation, untouched guards, and return
pointers. Expected bytes are computed per index so the oracle does not call the
same memory primitives. Fresh CPU-selected Hunks pass the memory check and all
eight runtime groups on matching FS-UAE 68020/30/40/60 profiles; the M68020
Hunk also passes on Miggy1200 without Guru. M68080 links but has no Apollo
run. The M68040/60/80 linked `memcpy` contains `MOVE16`, while M68020 does
not. Functional passes do not establish a speed gain; see
[hardware evidence](../hardware-evidence/2026-12-04/README.md).

With integer CPU features separated from FPU features in LLVM and Rust,
fresh `stdcheck` Hunks pass all eight runtime groups on FS-UAE 68020 and
68060. The M68020 Hunk also passes on Miggy1200 without Guru. M68060
soft-float codegen calls `__muldi3` for 64-bit multiplication instead of
emitting the trapping two-register `MULU.L`; physical M68060 behavior remains
unqualified. See [CPU profiles](CPU_PROFILES.md) and
[hardware evidence](../hardware-evidence/2026-12-03/README.md).

After the LLVM `ADDQ`/`SUBQ` fix, packaged Rust rebuilt `stdcheck` as a
947,724-byte Amiga Hunk (SHA-256
`6b4b5943f9bb82653336e8faf29eae9853c2bcbf19873f42acbb84288d47bd0d`).
Its default eight-group suite passed on FS-UAE 68020. Fresh `threadcheck`
(SHA-256 `0648fbcc6af9b750e54a1faa121323decb65af39cd4feab06afc89487de85860`)
passed all 13 checks there. Both passed on Miggy1200 and returned to Shell
without Guru; see [hardware evidence](../hardware-evidence/2026-12-02/README.md).
After 32-bit `leading_zeros()` began selecting `BFFFO`, fresh packaged Rust
built a 935,012-byte `stdcheck` Hunk (SHA-256
`cd84b613955aacea3c45dcdb6c665b7227345c8ced99036f9296b22ce4dba8ba`).
Zero and nonzero results and the full eight-group suite pass FS-UAE 68020 and
Miggy1200; focused core checks pass FS-UAE 68030/40/60 using the same Hunk.
The Hunk is 12,712 bytes smaller than the prior qualified build, a net
observation spanning an added runtime check, not an isolated instruction cost.
The M68k backend now lowers 32-bit `trailing_zeros()` without a zero-input
branch on 68020+. A fresh 935,244-byte `stdcheck` Hunk (SHA-256
`7aad33b8192fe8037c8811444e3036e4462c3e71efdc6143cf64b39b2100a2a5`)
checks zero and nonzero inputs. Focused core checks pass FS-UAE 68020/30/40/60;
the full eight-group suite passes FS-UAE 68020. This Hunk includes the new
runtime checks and has not run on Miggy1200.
The next backend build also lowers 8- and 16-bit leading and trailing zero
counts through 32-bit `BFFFO`. Fresh `stdcheck` (935,780 bytes, SHA-256
`5482356a5fe2d3c4b1f64cf692d819243a2daddf13c5d2759a8b5bd2384d48a7`)
passes zero and nonzero edge checks on FS-UAE 68020/30/40/60, plus the full
eight-group suite on 68020 and Miggy1200. Hardware run used
`CD0:stdcheck one "two words"` and returned to Shell without Guru; see
[`hardware-evidence/2026-12-02`](../hardware-evidence/2026-12-02/README.md).
With this backend, fresh upstream `coretests` Hunk (3,457,768 bytes, SHA-256
`78a3832cc37f8a04404b042db28fa61a6b8af145fe9da9d71b872120b88a242e`)
passed 2,725 runnable tests on FS-UAE 68040, with 5 ignored and 247
panic-abort cases filtered. Its `num::u8` group passed 45/45 on 68020 in one
boot. Its `num::u16` group passed 45/45 on 68020 across two boots: the first
Shell stopped launching tests after 43 successes, and both remaining tests
passed in a fresh boot. Full 68020 `coretests` qualification was still open at
that point.
Fresh upstream `coretests` Hunk (3,459,304 bytes, SHA-256
`36b15d03187be28e58efd6f8538fe24bdd6486f9a409e5ee17994ea2a69e6133`)
passed all 2,725 runnable tests on FS-UAE 68040 in one boot; 5 were ignored
and 247 panic-abort cases filtered. Its `num::u32` group passed 45/45 on both
68020 and 68040 in one boot per CPU. Earlier 68020 runs with shorter waits did
not complete, but the full group passed with a 600-second per-case timeout.
That Hunk's full `coretests` suite was not yet qualified on 68020.
With the `BFEXTU` backend, a newly linked upstream `coretests` Hunk
(3,459,756 bytes, SHA-256
`f487d9fbe327b9f24eba1b7aecfdec0a76e346684df7310d0efc7908314c3ce3`)
passed all 45 `num::u32` tests on Miggy1200: zero failed or ignored, 2,932
filtered. The Shell prompt returned without Guru. This is a focused native
check, not a full upstream suite run; see
[hardware evidence](../hardware-evidence/2026-12-03/README.md).
The current 3,459,964-byte `coretests` Hunk (SHA-256
`089321ff77b4ebee46cd21e3ad7f4a199345894d2e29dae86491651b4ae31242`)
ran on FS-UAE 68020 until `num::floats::zero::test_f16`, with no reported
failures. Output then stopped for 28 minutes and the emulator window went
black. That exact test passed in 0.06 seconds in a fresh boot. This run did
not establish full-suite completion; isolated 68020 continuation followed.
With 64 MiB Zorro III RAM, the same Hunk passed `test_f16` in a long 68020
boot but stopped producing output during
`num::flt2dec::estimator::test_estimate_scaling_factor` for over 11 minutes.
That test passed in the isolated continuation. A separate isolated boot later
stopped before `num::i128::test_isolate_lowest_one`; that case passed alone.
The isolated 68020 continuation passed 900 of its remaining 1,140 cases in
ten-test reboot batches, then `slice::select_nth_unstable` exceeded a
600-second per-case timeout. That upstream test checks 500-element inputs with
quadratic validation inside each pivot and repeated random trials; no failure
was reported before the timeout. An unchanged test also exceeded a 2,400-second
FS-UAE 68020 inactivity limit without failure. The fork now uses linear
checks against the pivot, preserving the selection workload and strengthening
the first-pivot comparator case. Fresh 3,459,492-byte `coretests` Hunk
(SHA-256 `9a438ea2fa01e87a001c7a7061d7158b4736886c3d06b16dfe81269ada16cb39`)
passed the exact test on FS-UAE 68020 in 431.13 seconds and Miggy1200 in
376.16 seconds, with no Guru. Its isolated 68020 suffix through the final
Waker test passed in separate boots: 221 cases through `unicode::lowercase`,
then 13 from `unicode::lt` through `waker::test_waker_getters`. The
continuation passed through `unicode::lowercase`, then
the next test produced no result file in the same FS-UAE boot. Exact
`unicode::lt` passed after reboot and on Miggy1200 in 79.11 seconds without
Guru. A direct `slice::memchr` group run passed 16/16, including six cases
between the earlier 900-case checkpoint and selection test. The 47-case
float-to-integer gap before that checkpoint completed across boots: 45 passed
and two upstream stress tests were ignored. Its first 40 cases finished in
four ten-test batches; the next boot never created a first result file, while
all seven remaining `i128` cases passed in fresh boots. That superseded boot
was stopped after the independent run completed. These isolated runs did not
establish full single-boot 68020 qualification.
The slow `num::flt2dec::strategy::dragon::exact_sanity_test` passed the same
M68020 Hunk on FS-UAE 68020 in 472.19/472.20 seconds, on Miggy1200 in 356.16
seconds, and under FS-UAE 68040 in 12.71 seconds. That timing contrast is
emulator-profile behavior, not evidence of CPU-specific compiler tuning.
The isolated-test idle watchdog now resets when stdout or stderr grows;
`exact_f64_random_equivalence_test` passed with a 60-second idle limit despite
running longer than that. The bounded-range runner also passed an exact
two-case Waker replay. The runner now waits for `finished` content in its
completion marker before terminating FS-UAE; the Waker replay still passes
after this fix. A 39-case `num::i128` replay passed all 39 cases with no
ignores across four ten-case reboot batches on FS-UAE 68020. The same 39 cases
also passed across five eight-case reboot batches. An earlier 47-case replay
stalled on its fifth boot; this run crossed that reboot count. These replays
alone do not establish whether the marker race explains every lifecycle stall.
The same 3,459,492-byte Hunk then completed the full selected upstream
`coretests` suite in one FS-UAE 68020 boot with `uae_cpu_speed=max`:
2,725 passed, 0 failed, 5 upstream ignored, and 247 panic-abort cases filtered
in 6,924.58 seconds. The runner returned success after the AmigaDOS completion
marker. This run crossed the earlier long-boot stall points at
`num::flt2dec::estimator::test_estimate_scaling_factor`,
`num::floats::zero::test_f16`, and `unicode::lt`. It qualifies this Hunk and
emulator profile; it does not establish the cause of earlier intermittent
stalls or certify ignored, filtered, or native-hardware cases.
The identical M68020 Hunk also completed the full selection on FS-UAE 68060
with `uae_cpu_speed=max` and 64 MiB Zorro III RAM: 2,725 passed, zero failed,
5 ignored, 247 filtered in 155.93 seconds. This is 68060 runtime compatibility
evidence, not M68060-selected code generation.
The same Hunk completed the full selection on Miggy1200: 2,725 passed,
0 failed, 5 ignored, and 247 filtered. It returned to Shell without Guru.
The board result and Hunk hash are in
[hardware evidence](../hardware-evidence/2026-12-03/README.md).

Fresh upstream `std` unit Hunk (1,813,648 bytes, SHA-256
`9c2bd4d9436264aa0d90d23effc7952823eae65248fe14c5a579e6798ce2f2eb`)
passed all 367 listed cases on FS-UAE 68020 and 68040 in one boot per CPU:
355 passed, 12 ignored on each. The `PIPE:` Queue-Handler was mounted for
process tests. An earlier 68020 attempt stopped after 76 cases; a repeat with
a 600-second per-case timeout completed all 367. No runtime fix was needed.

With the small-count backend, fresh upstream `std` unit Hunk (1,817,172 bytes,
SHA-256 `2e87708b629b933ca2e27720743187a92828ec8df37fcd4a12c96bbe80ae1295`)
passed all 367 listed cases on FS-UAE 68020 and 68040, in one boot per CPU:
355 passed, 12 ignored on each. The `PIPE:` Queue-Handler was mounted.
The same backend's fresh 935,780-byte `stdcheck` Hunk (SHA-256
`5482356a5fe2d3c4b1f64cf692d819243a2daddf13c5d2759a8b5bd2384d48a7`)
passed all eight runtime groups on Miggy1200 and returned to Shell without
Guru. The required invocation and screenshot are in
[`hardware-evidence/2026-12-02`](../hardware-evidence/2026-12-02/README.md).

Fresh upstream `std` unit Hunk (SHA-256
`5fa72510a1859be185a6a958e175073544ef28b5389bd9792d640daab3b7e061`)
completed all 367 listed cases on FS-UAE 68020: 355 passed, 12 ignored. One
long boot stalled after case 344 with a black emulator screen, before the
next test created output. That test passed alone, and all remaining 23 cases
completed when rebooting after every ten tests. The long-boot stall remains
unexplained and needs runner/emulator diagnosis.

Prior upstream `std` unit Hunk (SHA-256
`8c652704e52c98862ad9edd89bafa44e571ff4016e7f0d6b13afdab71b711537`)
completed on FS-UAE 68020: 355 passed, 12 ignored, and 11 `should_panic`
cases filtered for panic-abort. Each test ran in a fresh Amiga process; the
disposable boot included AmigaOS `Echo`, `CD`, `Mount`, and Queue-Handler.
FS-UAE's uncapped clock shortened the run without changing 68020 instruction
selection. This does not certify ignored cases or real hardware.

The newer 1,819,740-byte `std` unit Hunk (SHA-256
`b15a577bce102ea011db79919e3dd4cae6d70c90b4110f9d6d188f7ca1ed40ff`)
covered all 368 selected cases on FS-UAE 68020: 356 passed, 12 ignored, and
11 `should_panic` cases excluded for panic-abort. First boot completed 273
cases, then Shell stopped launching `net::tcp::tests::test_read_timeout` and
the runner timed out after 600 seconds with no result file. Resuming from
that exact case in fresh boots of ten cases completed the other 95: 90 passed,
5 ignored. The test itself passed on restart. The long-boot stall remains
unexplained; these results do not constitute one uninterrupted full run.

A fresh upstream `std` unit Hunk (1,825,876 bytes, SHA-256
`ffdaf24f1818f9b8b56b8b4bbb5c610be83510f1f600a7c599dc7dffe8a3ec58`)
lists 379 cases after adding upstream `fs::Dir` tests; 368 are selected after
excluding 11 `should_panic` cases under the target's panic-abort strategy. Its 108
filesystem cases passed on FS-UAE 68040: 107 passed, 1 ignored, with each
case in a fresh Amiga process and ten cases per boot. FS-UAE 68020 covered
the same 108 across two runs: first completed 60, then timed out at
`set_get_permissions_nofollows`; rerunning the remaining 48 in fresh boots
passed 47 with 1 ignored. The timed-out test also passed alone on 68020 and
in the replayed ten-case batch. This intermittent boot stall remains
unexplained. The same Hunk then completed all 368 selected cases in one boot
per CPU on FS-UAE 68020 and 68040: 356 passed, 12 ignored on each. Neither
emulator run certifies ignored or excluded panic cases, alternate DOS handlers,
or Miggy1200 hardware.
`--list-ignored` on the fresh Hunk identifies 11 ignored cases that require
panic unwinding (five hash collection tests, one stdio test, five thread tests)
and `fs::tests::recursive_rmdir_toctou`, which upstream ignores because it
runs for 1,000 seconds. These are not missing filesystem or collection APIs.

With the Amiga filesystem and socket fixes, a fresh upstream `stdunit` Hunk
(1,828,788 bytes, SHA-256
`2601cdf5caebd5789b3b3635730cafd36305841992ade36fc47ed36b20c69bc5`)
passed its full selected suite in one boot on FS-UAE 68020 and Miggy1200:
358 passed, 0 failed, 12 ignored, 11 panic-abort cases filtered on each.
The board run took 274.43 seconds, returned to Shell without Guru, and used
its own lwIP socket stack. [Hardware evidence](../hardware-evidence/2026-12-03/README.md)
records the failures that led to these fixes. The final source removes a
redundant `TCP_NODELAY` readback; its focused regression passes FS-UAE 68020
and Miggy1200.
That final M68020-targeted `stdunit` Hunk (SHA-256
`f1641892162b43b072fd6329bb0294f49a1e48fdf147bd96eecbaca73773d585`)
passed the full selected suite on FS-UAE 68020, 68030, 68040, and 68060:
358 passed, 0 failed, 12 ignored, and 11 panic-abort cases filtered on each
profile (317.13, 17.26, 15.46, and 15.16 seconds respectively). The same
final Hunk also passed 358/0/12 with 11 filtered on Miggy1200 in one process
and returned to Shell without Guru. These runs check runtime compatibility,
not CPU-selected code generation.

After fixing timed waits in foreign DOS processes, a fresh upstream `stdunit`
Hunk (1,827,968 bytes, SHA-256
`a01bffbc583cd8b02d1e990debe0909f49c333335c5d8e19347f605da364269b`)
passed 358/0/12 with 11 panic-abort cases filtered on FS-UAE 68020 and
Miggy1200. The board returned to Shell without Guru; [native evidence](../hardware-evidence/2026-12-03/README.md)
records the exact Hunk, ISO hash, and screenshot. This qualifies the broader
`std` suite against the wait fix, not the ignored or filtered cases.

Fresh CPU-selected internal `std` unit Hunks built from current source with
`-C target-cpu` and soft float passed the full selected suite on matching
FS-UAE profiles. Each run passed 358 cases, failed zero, ignored 12, and
filtered 11 `should_panic` cases for panic-abort. `x.py test` built each Hunk,
then failed only when it tried to execute the Amiga binary on the Mac host;
`test-upstream-fsuae.py` ran that Hunk natively in the emulator.

| Selected CPU | Hunk bytes | SHA-256 | FS-UAE elapsed |
| --- | ---: | --- | ---: |
| M68020 | 1,829,884 | `867be2ed4f8fe64d245fdb8ba541f69d0bf66d71c2919b50202e81b5b8c7992c` | 312.22 s |
| M68030 | 1,829,884 | Same as M68020 | 18.22 s |
| M68040 | 1,829,956 | `ec2954d055a040a36220587b6f49dbaaafd3f93700f23a80d246f934f9fa79dd` | 16.50 s |
| M68060 | 1,833,568 | `0953d583a6d135cea42692bdea67090e3e0e827e52751663ec33fee344610810` | 16.54 s |

M68020 and M68030 Hunks are byte-identical. These runs establish selected
CPU functional behavior under FS-UAE, not CPU-specific performance or physical
68030/68040/68060 hardware. The exact M68020 Hunk also passed 358/0/12 with
11 filtered on Miggy1200 in 272.72 seconds and returned to Shell without Guru;
see [hardware evidence](../hardware-evidence/2026-12-03/README.md).

After rebuilding the Rust distribution from current sources, fresh Cargo
Hunks for ten further upstream `std` integration targets passed all 17 cases
on FS-UAE 68020: `builtin_clone`, `eq_multidispatch`, `istr` (5),
`log_variants`, `minmax_stability`, `seq_compare`, `slice_from_array`,
`sync_view` (4), `type_name_unsized`, and `volatile_fat_ptr`. The separate
upstream `panic_safety_traits` case passed FS-UAE 68020 and Miggy1200. These
cover named generic contracts and do not replace API-wide qualification.
The upstream `ambiguous-hash_map` compile-only regression now builds as an
M68020 Amiga Hunk and returns to the Shell on FS-UAE 68020. It checks macro
name resolution and has no runtime assertion. Vamos reports a stack-overflow
warning for this Hunk even with a larger emulator stack: its `StackSwap`
implementation leaves the task's `tc_SPLower` stale, while the Novus exit
guard reads that field. Do not use that Vamos warning as AmigaOS evidence.
The `istr` and `sync_view` Hunks also passed all nine cases on Miggy1200 and
returned to Shell without Guru.
The separate upstream `create_dir_all_bare` case passed on FS-UAE 68020 and
Miggy1200 from the same fresh Cargo target build.

12 December 2026: Amiga `std::net` retry waits and TCP `connect_timeout`
now observe Ctrl-C and return `Interrupted`. A Rust `nslookup` built from
the updated `std` resolved a name through Miggy1200's live Roadshow DNS
server (exit 0), then stopped a separate waiting UDP query on Ctrl-C well
before its 20-second timeout (exit 20). Its socket cleanup returned to Shell
without Guru. Other socket stacks and cancellation during every TCP phase
remain unqualified.

| Public `std` surface | Current Amiga evidence | Remaining verification |
| --- | --- | --- |
| `any`, `array`, `async_iter`, `cell`, `char`, `clone`, `cmp`, `convert`, `default`, `field`, `future`, `hint`, integer modules, `intrinsics`, `iter`, `marker`, `mem`, `ops`, `option`, `pin`, `ptr`, `range`, `result`, `unsafe_binder` | Reexported from target-built `core`; upstream `coretests` passed 2,725 cases on FS-UAE 68020, 68030, 68040, and 68060 and Miggy1200, with 5 ignored and 247 panic-abort cases filtered in each full run. `Future::poll`, `poll_fn`, `Poll`, an `async` block, and cancellation drop pass FS-UAE 68020/30/40/60 and Miggy1200. | Ignored and panic-abort cases, broader async behavior, and architecture-specific intrinsics remain unqualified. |
| `borrow`, `boxed`, `fmt`, `format`, `rc`, `slice`, `str`, `string`, `vec` | Reexported from target-built `alloc`; formatting, allocation, strings, vectors, and collection backing storage run in `stdcheck`. Upstream `alloc` unit Hunk passed on FS-UAE 68020 and Miggy1200: 289 passed, 21 ignored, 28 filtered on each. Separate integration Hunk passed on FS-UAE 68020 and 68040 and Miggy1200: 1,239 passed, 144 ignored, 120 filtered, zero failed on each. Fresh `alloc::io` integration group passed 127 with 2 panic-dependent ignores on FS-UAE 68020 and Miggy1200. Miggy1200 also passed all 326 runnable `sort` cases in a focused run. `Vec::try_reserve_exact` returned an error for a request beyond free memory and a later small allocation succeeded on FS-UAE 68020 and Miggy1200. | Panic-abort exclusions, fragmented-memory failure, and large-memory cases remain. |
| `ascii`, `byte_str`, `error`, `ffi`, `hash`, `num`, `pat`, `view` | Modules compile as part of Amiga `std`; selected string, error, hash-map, and numeric calls run in `stdcheck`. Fresh upstream `std::error` passed 14 cases and `std::num` passed 25 on FS-UAE 68020 and Miggy1200. Upstream `std::ffi` passed 19 cases on FS-UAE 68020. `std::os::amigaos::ffi` now exposes byte access; a non-UTF-8 name passed real file I/O in the full eight-group `stdcheck` suite on FS-UAE 68020 and Miggy1200. `byte_str`, `pat`, and `view` are unstable. | API-wide runtime coverage is missing; unstable modules need explicit decision and tests before certification. |
| `collections` | Hash and tree maps/sets, deque, heap, and selected iterators pass FS-UAE and Miggy1200. Upstream `std::collections::hash` unit tests passed on FS-UAE 68020: 71 passed, 5 ignored, 0 failed, each in a fresh Amiga process; one `should_panic` case was excluded. Upstream `alloc::collections::btree::map::tests` passed 117 on Miggy1200, including two million-iteration stress cases; 14 were ignored. | Remaining methods and edge cases, especially other `alloc` collection modules; panic-dependent ignored tests. |
| `env`, `path`, `os::amigaos` | DOS variables, argument/path handling, temp directory, current executable, and Amiga-specific process/memory extensions have selected native probes. Fresh upstream `std::path` passed 31 tests on FS-UAE 68020 and Miggy1200; one panic case was filtered. It previously passed on FS-UAE 68040. Fresh `std::env` passed 6 and `env_modify` passed 7 with one platform ignore on FS-UAE 68020 and Miggy1200. | Resident launch, alternate handlers, unusual assigns/volumes, and full path API differential coverage. |
| `fs`, `io` | DOS files, metadata, links, directories, buffered I/O, pipes, locks, and terminal detection have native probes. Fresh upstream filesystem unit suite passed 107 tests with one ignored on FS-UAE 68020/40 and Miggy1200. After `create_new`, sync, append, and file-replacing `rename` were implemented, the rebuilt suite passed 109 with one ignored on FS-UAE 68020, each test in a fresh process, including upstream `open_flavors` (previously excluded) and full eight-group `stdcheck`; Miggy1200 passed `stdcheck` default, command, spawn, and output modes with this build; upstream unit groups ran on FS-UAE only. Hardware exposed and verified the `create_dir_all(".")` fix. Upstream `std::io` error/stdio unit suite passed 16 with one ignored on FS-UAE 68020, each in a separate process. Current-source `alloc::io` group passed 127 with 2 ignored on FS-UAE 68020 and Miggy1200, covering buffered readers/writers, copy specializations, cursors, read limits, line handling, and error paths. `Read::take` and `Read::chain` feeding `io::copy` across a real DOS file and `Cursor` passed with all eight `stdcheck` groups on FS-UAE 68020 (Hunk SHA-256 `dc78bb2de27999f999cdacfa2b9c7f6c3f66206ecda94187eaff5911f5bc248d`). | Append and replacement of an existing file are best effort, not atomic across handles or processes; see function status. Sync depends on the handler's `ACTION_FLUSH`. Other DOS handlers and OS error paths remain unverified. |
| `io::pipe` with subprocess | Fresh upstream `pipe_subprocess` passed FS-UAE 68020 and Miggy1200; earlier Hunk passed FS-UAE 68040. The board used its installed `PIPE:` service; FS-UAE used AmigaOS Queue-Handler. | Availability and behavior on other AmigaOS installations remain unqualified. |
| `net` | IPv4 TCP, UDP, DNS, socket options, and errors pass FS-UAE `bsdsocket.library` emulation and Miggy1200 Wi-Fi stack. Upstream `std::net` unit suite passed 70 tests with none ignored on FS-UAE 68020, each in a fresh Amiga process. TCP `connect_timeout(Duration::MAX)` and uninitialized `read_buf` regressions also pass. `connect_timeout` sizes its `WaitSelect` bitset for the actual descriptor. Miggy1200 exposed stack-specific bind/connect results and socket-option limits; Amiga tests now check valid results, and the backend maps `ENOPROTOOPT`/`EOPNOTSUPP` to `Unsupported`. Fresh upstream TCP and UDP groups passed 37/37 and 15/15 on Miggy1200 and FS-UAE 68020. | IPv6 unavailable on current stack; alternate adapters/stacks, descriptors above 255, and stress tests remain unverified. FS-UAE emulation cannot preserve `SO_LINGER` duration; Miggy1200's lwIP stack does not support TTL setters and starts TCP sockets with `TCP_NODELAY` enabled. |
| `process` | Spawn, wait, output, stream redirection, Shell search, resident commands, and child-local `env` pass native probes. An explicit `Command::env("PATH", ...)` or inherited `std::env::PATH` now searches semicolon-delimited directories after resident/current-directory lookup; fresh upstream process spawning passed FS-UAE 68020 and Miggy1200 with a missing first path entry, following an earlier FS-UAE 68040 pass. | Per-child `env_clear`/`env_remove` act on local variables only and cannot hide global `ENV:`; `kill` is a Ctrl-C request, not forced. Long stress and handler variants remain. |
| `sync`, `thread`, `task` | Spawn/join, TLS, mutexes, condition variables, channels, barriers, and parking pass native probes. `task::Context` and an `Arc<Wake>` Waker pass pending-then-ready polling, `wake_by_ref`, clone, and consuming `wake` on FS-UAE 68020/30/40/60 and Miggy1200. Fresh upstream `std::sync` passed 287 tests (44 ignored, 3 panic cases filtered) on FS-UAE 68020 and Miggy1200; it previously passed on FS-UAE 68040. Fresh thread-local suite passed all 12 and `std::thread` passed all 5 on FS-UAE 68020 and Miggy1200. Upstream `thread::tests` passed 26 on Miggy1200; 5 unwind-dependent tests were ignored. A bare Exec task now spawns and joins a Rust DOS-process worker, which resolves `current_exe` and reads `RAM:`; focused FS-UAE 68020/40 and full FS-UAE 68020/Miggy1200 `stdcheck` pass. | Executor scheduling remains unqualified. A spawned thread and the main thread each get a 256 KiB stack by default. `thread::Builder::stack_size` or `RUST_MIN_STACK` changes a thread's, and the link argument `--stack=BYTES` (`-C link-arg=--stack=BYTES`) the main thread's. A stack overflow is reported only if it damages the 64 guard bytes at the stack's low end and the thread then ends normally; a larger frame steps over them and hangs or corrupts memory. |
| `time` | `SystemTime`, `Instant`, sleeps, locale offset, and clock-correction probes pass. Fresh upstream `std::time` passed all 14 tests on FS-UAE 68020 and Miggy1200; it previously passed on FS-UAE 68040. `Instant::now()` opens `timer.device` once per Rust thread and closes it through TLS destruction. Foreign DOS `NP_Entry` tasks use a scoped handle per read because they lack Rust TLS cleanup; a 17-read monotonic probe passes FS-UAE 68020 and Miggy1200. A 128-read check and 40 worker-first clock runs also pass both. Bare Exec-task `thread::sleep` and `Condvar::wait_timeout` use `timer.device` and pass FS-UAE 68020/30/40/60 plus Miggy1200. The GMT offset is read from `locale.library` once per program and cached, so a time-zone change during a run is not seen. | Positive GMT offsets, older locale/timer versions, measured clock-read latency, timer failure handling in foreign tasks, and other foreign Exec-task forms remain unqualified. |
| `panic`, `backtrace` | Panic-abort path has native diagnostic probes. Live `Backtrace` captures main/worker stacks and prints Hunk offsets on FS-UAE and Miggy1200. A linked-two-`std` worker-abort regression exits with code 20 and returns to Shell on FS-UAE 68020 and Miggy1200; `Thread::join` observes pending exit before reading the missing worker result. Upstream `panic_safety_traits` passed on FS-UAE 68020 and Miggy1200 from a fresh target build. Panic unwinding works in `panic = "unwind"` builds: `catch_unwind`, `resume_unwind`, destructors during unwind, `JoinHandle::join` errors, and mutex poisoning pass `stdcheck --novus-check unwind` on FS-UAE 68020 and Miggy1200. See [Panic unwinding](#panic-unwinding). | Function names need the `.sym` file beside the program; without it frames print as Hunk offsets. The frame scan in `panic = "abort"` builds is best effort. Unwinding restores integer registers only. `panic = "abort"` builds end the process on panic. |
| `f32`, `f64`, `f16`, `f128` | `f32` add/sub/mul/div/sqrt pass 6,340-pair and `f64` add/sub/mul/div/sqrt pass 3,241-pair bitwise checks with M68020 Hunks on FS-UAE 68020/30/40/60 and Miggy1200, including the 68040 FPU and Miggy1200 software paths. Broader `f32`/`f64` math checks pass FS-UAE and Miggy1200. Runtime-sourced `f16` arithmetic, conversion, classification, `sin`, `exp`, `ln`, and `sqrt`, plus `f128` arithmetic, conversion, classification, `sqrt`, rounding, `mul_add`, `sin`, `cos`, `tan`, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log2`, and `log10` pass FS-UAE 68020/40. Binary128 `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `asin`, `acos`, `atan`, `atan2`, `cbrt`, `hypot`, `powf`, `erf`, `erfc`, `gamma`, and `ln_gamma` pass reference and special-value checks on CPU-selected FS-UAE 68020/30/40/60. | Other values/functions, physical FPU modes, CPU-specific performance, and real hardware beyond 68020 remain. |
| `random` | `SystemRng` uses optional `novusrng.library`; hardware entropy provider passed native fills and stress. | Entropy quality and broader RNG APIs remain. `random` module is unstable in this Rust fork. |
| `simd`, `arch` | Unstable portable SIMD compiles to scalar 68k code. The upstream `core_simd` test suite passes on FS-UAE 68040: 27 test Hunks, 17,168 tests passed, 0 failed. Earlier four-lane and two-lane probes passed FS-UAE 68020/30/40/60 and Miggy1200. `arch` is reexported from `core`; it has no m68k module. | 68020-68060 have no vector instructions, so SIMD types bring no speedup. The suite has not run on 68020 or Miggy1200. Its `f64` group overflows the 32 KiB default thread stack and needs `RUST_MIN_STACK`. |
| `autodiff`, `offload` | Unsupported. `autodiff` needs the Enzyme LLVM plugin, which this toolchain does not build; `offload` needs an accelerator runtime that AmigaOS lacks. | Use fails at compile time. |

M68060-selected `compiler-builtins` now supplies a 94-byte `__muldi3` using
legal 16-bit and low-32 multiply forms. Its 400-product differential smoke
passes under `vamos` 68040; focused core and full `stdcheck` suites pass
FS-UAE 68060. This qualifies the tested `u64` and `i64` product cases on the
emulated target, not native 68060 performance or every integer edge case.

The follow-up M68020-built memory probe also checks failed reallocation:
`Vec::try_reserve_exact` leaves pointer, length, and contents intact, then a
small growth succeeds. Focused checks passed FS-UAE 68020/30/40/60 and
Miggy1200; the changed Hunk passed its full suite on FS-UAE 68020 and
Miggy1200. Other FS-UAE profiles check runtime compatibility, not
profile-specific code generation.

## Panic unwinding

`m68020-unknown-amigaos` now defaults to `panic = "unwind"`. The Novus crate
workspace keeps `panic = "abort"` in its release profile; a project opts in by
removing that line or passing `-Cpanic=unwind`. `std` is rebuilt per project,
so an abort build carries no landing pads or unwind tables.

Pieces:

- LLVM M68k backend: return address uses DWARF column 24 (FPU registers moved
  to 16-23 to match GCC), CFA offsets have the correct sign, and registers
  stored by the prologue `MOVEM` are described at their real slots. A frame
  that realigns its stack describes those slots with `DW_CFA_expression`
  relative to the stack or base register.
  Personality, LSDA, and type pointers are PC-relative, so tables need no
  load-time relocation.
- `amiga-link` keeps `.eh_frame_hdr`, `.eh_frame`, and `.gcc_except_table` in
  the load image and exports `__eh_frame_hdr`.
- `library/unwind/src/amigaos.rs` is the unwinder: binary search of the LLD
  lookup table, a small call-frame interpreter, and two assembly entry points.

Cost, measured on `stdcheck` (M68020, `opt-level = "s"`, LTO): abort build
1,030,236 bytes; unwind build 1,265,592 bytes, 22.8% larger. No run-time cost on paths that do not panic.

Limitations:

- Only D0-D7 and A0-A6 are restored. This loses nothing: the M68k backend's
  callee-saved set is D2-D7 and A2-A6 (`CSR_STD`), so compiled code never
  expects an FPU register to survive a call. Default builds are soft-float on
  every CPU profile and never allocate an FPU register. `inline-fpu` builds
  allocate FP0 and FP1 only, and `amiga-link/src/float-fpu.s` uses the same
  two; both are scratch in the GCC and SAS/C convention. C callers' FP2-FP7
  are therefore safe today. If the backend ever allocates FP2-FP7, they must
  join `CSR_STD` and the unwinder must restore them.
- Unwinding stops at any frame without unwind tables. `extern "C"` callbacks
  entered from AmigaOS abort on panic, as Rust requires.
- The interpreter handles the call-frame instructions this backend emits. An
  unknown instruction or pointer encoding ends the unwind and the panic
  runtime aborts. The only DWARF expression accepted is the single
  register-plus-offset form this backend emits for realigned frames;
  remember/restore state is not implemented.
- `_Unwind_Backtrace` and forced unwinding are not provided.

Evidence, 2026-12-04: `stdcheck --novus-check unwind` passes on FS-UAE 68020
and [Miggy1200](../hardware-evidence/2026-12-04/README.md). The unwind
`stdcheck` Hunk also passes default, command, spawn, output, path-search,
resident, and backtrace modes on FS-UAE and default, backtrace, command, and
spawn on Miggy1200. Upstream `std` unit groups run with `should_panic` and
unwind-dependent tests included, each test in a fresh FS-UAE 68020 process:
`thread::tests` 32 passed, `collections::hash` 77 passed, `io::stdio` 8
passed, names matching `panic` 11 passed, names matching `backtrace` 3 passed,
`fs::tests` 114 passed with 1 ignored, and `process::tests` 19 passed; none
failed (2,433,740-byte Hunk, SHA-256
`e8c636725c8dc9c35ae736e17b639992ac75cd73de84b5db36e42eea6fe340d4`). The
process group needs `--queue-handler-root` so the boot drive mounts `PIPE:`;
without it piped spawns fail with error 205. With `should_panic` cases
included and nothing filtered, upstream `coretests` (3,791,840-byte Hunk,
SHA-256 `702e76a4483ebea118d3110573d6940783d0963d0ae432ca2a78af2a8e806f19`)
passed 2,997 with 2 upstream-ignored and 0 failed on both FS-UAE 68020 and
FS-UAE 68040; the 247 cases filtered in earlier runs now execute. Upstream
`alloctests` integration (3,567,208-byte Hunk, SHA-256
`ad04d3e73c44ff2de984a75e99b67c2ee7dba6be4ac507640bcc314e3d0e36a9`) passed
1,503 of 1,503 on FS-UAE 68040 with 256 MiB Zorro III memory; its unit Hunk
passed 338 of 338 and both allocation-error Hunks passed. Those runs predate the final toolchain; see
[Final toolchain evidence](#final-toolchain-evidence-2026-12-05).

FS-UAE's `A1200/020` model is cycle-exact, so `--cpu-speed=max` has no effect
there and the 68020 `coretests` run took 7,345 emulated seconds at 1:1 wall
time. `test-upstream-fsuae.py --warp` sets `warp_mode = 1`, which drops the
frame throttle and keeps the cycle-exact core: one `coretests` case reported
117.3 emulated seconds with and without it while wall time fell from 134 to
21 seconds. Earlier
sections of this audit that count panic-abort cases as filtered describe runs
made before unwinding existed.

### Final toolchain evidence, 2026-12-05

The toolchain was rebuilt after three changes: the LLVM MergeFunctions fix
below, the opt-in `inline-fpu` backend
([CPU profiles](CPU_PROFILES.md#inline-fpu-code-for-6804068060)), and a cached
GMT offset in `std::time`. Default builds do not enable `inline-fpu`.

Upstream suites, FS-UAE 68020 with `--warp`, `should_panic` cases included,
nothing filtered: `x.py test library/std library/coretests library/alloctests`
builds 32 test Hunks. All pass: 5,694 tests passed, 0 failed, 6 ignored.

| Hunk | Bytes | SHA-256 | Result | Wall time |
| --- | ---: | --- | --- | ---: |
| `std` unit, one process per test | 2,455,448 | `65a0da7e5fc7cc8956c2920261cfb25bde0414f561d6905a50be2df4521644ae` | 380 passed, 1 ignored | 143 s |
| `coretests` | 3,841,984 | `0e798f8f301909d31a9e8b287ae4be9ac6e03c035bfce2913e80d1a5ac637b4c` | 2,997 passed, 2 ignored | 1,097 s |
| `alloctests` integration, 256 MiB Zorro III | 3,621,016 | `d72bad04a3b256a41037785ab58d093f606d920125aadf8bb77e3cbf235b8feb` | 1,503 passed | 262 s |
| `alloctests` unit | 2,138,952 | `4b413ef9d2d0df9dc8e8a3b5cfd648f857c9b36c28ad7eb27e94bc831aa88a80` | 338 passed | 96 s |
| `std::sync` integration | | | 338 passed, 2 ignored | 44 s |
| 27 smaller `std` and `alloc` integration Hunks | | | 138 passed, 1 ignored | 2-3 s each |

The six ignored tests carry upstream's own `#[ignore]`: two `flt2dec` random
tests ("too expensive"), `recursive_rmdir_toctou` ("takes too much time"), a
flaky oneshot test, the read-lock reader-limit test, and `env_home_dir`
(`unix` and `windows` only).

Miggy1200. The same `std` unit, `alloc` unit, `alloctests`, and `coretests`
Hunks (same SHA-256 as the table) ran on the board from CD: `alloc` unit
338 passed, `alloctests` 1,503 passed, and `coretests` 2,997 passed with
2 ignored in 6,105 s, all with 0 failed. The `std` unit Hunk ran as one
process per test from a Shell script, as it does under FS-UAE: 381 tests ran
and the script printed no `FAIL` line. Screenshots and the other board checks are in
[hardware evidence](../hardware-evidence/2026-12-04/README.md#final-toolchain-2026-12-05).

FS-UAE stalls. During the sweep the `std` unit run and `coretests` each
stopped once: the emulator kept running but the Shell never continued. The
cause is FS-UAE, not Novus code: a Startup-Sequence of 4,000 plain
`Echo lineN >SYS:fN.txt` lines, with no Novus program on the disk, stalled in
4 of 6 runs under `--warp`, more often with other emulators running. The
old and new `std` unit Hunks differ in 9 bytes, all line numbers, and the
old one passed in the same hour. Both suites passed when rerun. Since then
`test-upstream-fsuae.py` boots again from a test that stalls and fails only
if the same test stalls twice; it prints `stalled at <test>` each time. Three
concurrent `std` unit runs then passed 380 each, one of them after five
stalls. A real intermittent hang shorter than two in a row would be hidden
by this, so the board run above is the check that does not depend on it.

Doctests. `std`, `core`, and `alloc` doctests run through
`smoke/doctest-fsuae.py` (see [README](README.md)), one Amiga process per
example (`--merge-doctests=no`), 6,653 distinct Hunks:

| Crate | Passed | Failed | Ignored by rustdoc attributes |
| --- | ---: | ---: | ---: |
| `std` | 1,237 | 3 | 34 |
| `core` | 6,301 | 12 | 86 |
| `alloc` | 992 | 0 | 4 |

Those counts are FS-UAE 68040. On the 68020 profile every Hunk returned the
same exit code, except one that stalled in the emulator (previous paragraph)
and returned 0 when run again alone. The fifteen failures are the
`std::random` and `core::random` examples: they need the optional
`novusrng.library`, which FS-UAE lacks. Their four Hunks return 0 on
Miggy1200 ([hardware evidence](../hardware-evidence/2026-12-04/README.md#final-toolchain-2026-12-05)).

Examples adjusted for the target: the `process::Command` example no longer
runs `sh`; the `OnceLock` list example uses a shorter list so its recursion
fits a 32 KiB stack; eight `core::mem` and `Layout` examples that assert
4-byte alignment for 32-bit integers are `ignore-m68020`, because m68k aligns
them to 2 bytes; the `VaList` example is `ignore-m68020`, because C-variadic
function definitions are unstable on m68k. The runner gives each example
`NIL:` as standard input so `BufRead::has_data_left` does not wait on the
console.

Merged doctests are not used. By default rustdoc compiles most examples of a
crate into one test binary. That binary runs every example on a libtest
thread, and the `core` one stops at the `MaybeUninit` array example; the
cause was not established (the 32 KiB thread stack is the suspect). Its
content hash also differs between two builds of the same source, so the
runner cannot replay its result.

Compiler crashes fixed. Two doc examples crashed LLVM on m68k:
`become` through a function pointer (`LLVM ERROR: SmallVector unable to
grow`) and `core::arch::return_address!()`. The first was a tail-call
selection pattern that folded the load of the callee across the stores of
outgoing arguments and made a cycle in the DAG; the pattern is gone. The
second was a missing lowering for `ISD::RETURNADDR`; depth 0 now reads the
return address slot, and greater depths return 0. Tests:
`llvm/test/CodeGen/M68k/CConv/musttail-indirect.ll` and
`llvm/test/CodeGen/M68k/returnaddress.ll`. Both doc examples now build and
pass. After this rebuild the four large upstream test Hunks are byte-identical
to the table above; the 32-Hunk 68020 sweep and the board runs were repeated
and pass with the same counts.

MergeFunctions. LLVM merged a function returning a pointer with an
identical one returning an integer. Rust's fast calling convention returns
pointers in A0 and integers in D0, so callers of the merged copy read the
wrong register; the
upstream `core_simd` `pointers` group failed 100 of 500 cases.
`FunctionComparator` now keeps pointer and integer types distinct on m68k.
`llvm/test/Transforms/MergeFunc/m68k-pointer-return.ll` and the first check in
`stdcheck --novus-check core` cover it; the `stdcheck` check failed before the
fix.

Portable SIMD. Upstream `core_simd` tests, built with unwinding, on FS-UAE
68040 with `--min-stack 1000000`: 27 test Hunks, 17,168 tests passed, 0 failed. Without the larger stack `f64_ops`
hangs at its 64-lane cases: the test thread overflows its 32 KiB stack.

`inline-fpu`. Opt-in FPU instructions for 68040/68060; details and limits are in
[CPU profiles](CPU_PROFILES.md#inline-fpu-code-6804068060). `coretests` built
with `-Ctarget-cpu=M68040 -Ctarget-feature=+inline-fpu` (3,830,128-byte Hunk,
SHA-256 `4db87cb7900f561753c62c468e68b2e2d130e309239243da4fb9e7bffbc10d2b`)
on FS-UAE 68040: 2,989 passed, 8 failed, 2 ignored. All eight failures are
one fault: two equal infinities compare unequal (`dec2flt` `inf`, `infinity`,
`large`, `massive_exponent`, `special_code_paths`; `complex_div`,
`complex_multiplication`; `floats::exp::test_f64`). FS-UAE 3.1.66 emulates
`FCMP` as a subtraction (`src/fpp.cpp`, `case 0x38`), and infinity minus
infinity is NaN, so it sets the NAN condition where a 68040 sets Z. This has
not been confirmed on a real FPU: Miggy1200 has none. The same Hunk on the
68020 profile, and the `inline-fpu` `stdcheck` on Miggy1200, print `This
program needs a 68040/68060 with FPU (built with inline-fpu).` and exit with
code 20.

Thread stress. `stdcheck --novus-check thread-stress [rounds]` runs four
workers that create nested directories, read the clock, and probe the boot
volume concurrently, under a watchdog. It passes FS-UAE 68020 for abort and
unwind builds and 40 rounds on Miggy1200. It was written for a hang in the
upstream `concurrent_recursive_mkdir` test (1 of 25 runs): every file-time
conversion opened `locale.library`, and concurrent opens through `ramlib`
stalled. `std` now reads the offset once per program. Twelve stress runs
passed after the change. Given the FS-UAE stalls found later, the emulator
may have contributed to that hang; the fix stands on the stack evidence
(workers blocked inside `OpenLibrary` for `LIBS:locale.library`).

`stdcheck` Hunks from this toolchain, rebuilt after the two LLVM crash fixes: abort 1,091,628 bytes, SHA-256
`4383476528cd98b567f699868120e644e22a36b274f5fb81837a9dcd3590eabe`; unwind
1,334,824 bytes, SHA-256
`7bc18cb6965db5b2ed8d265a4bf6cd605fc5e3d87857863966583fa369b52768`;
`inline-fpu` (M68040) 1,090,236 bytes, SHA-256
`7dd52959ce0ad6d9f3c67f8cc4b020ab09af0353a3d26e12f09b69c4458a6eb3`. FS-UAE
68020: abort passes default, core, backtrace, and thread-stress; unwind
passes those and unwind. Miggy1200 results are in
[board evidence](../hardware-evidence/2026-12-04/README.md#final-toolchain-2026-12-05).

### Heap allocator and typed memory, 2026-12-05

Heap. The global allocator used to call `AllocMem` for every allocation.
Exec walks its free list on each call, so a program holding thousands of
small objects spent seconds allocating. Layouts up to 512 bytes with
alignment up to 8 now come from 32 KiB chunks through one free list per
8-byte size class; larger or over-aligned layouts remain separate `AllocMem`
blocks. Chunks return to exec at program exit, panics included. Limits: a
freed small block serves only its own size class, and a chunk is not
returned before exit. `stdcheck --novus-check allocbench` on FS-UAE 68020
reports 2,148 ms for 20,000 short-lived buffers on an empty heap and 2,148 ms
with 10,000 boxes held, so held objects no longer slow allocation; Miggy1200
figures are in the board evidence.

Typed memory. `std::os::amigaos::memory::{Chip, Fast, Public}` are zero-sized
`Allocator` types (unstable `allocator_api`). The kind of memory is part of
the collection type: a function taking `&Vec<u16, Chip>` rejects `Vec<u16>`
and `Vec<u16, Fast>` with error E0308, checked with the stage 1 compiler.
Each allocation is one `AllocMem` call. `stdcheck --novus-check memory`
checks that a `Vec<u16, Chip>` buffer lies in chip RAM.

`stdcheck` Hunks: abort 1,103,628 bytes, SHA-256
`47e3ed88ca7e7077d9184e56e7e52c37c437cfb44262f37be5a6ace8c58b6d48`; unwind
1,353,616 bytes, SHA-256
`eacee2b04b6ecff05f915321789b6fa8235a361d7dbb55072de7baacb18d6099`;
`inline-fpu` (M68040) 1,102,220 bytes, SHA-256
`a551016f82c77c6da6728f1b3197729d6391bc37afa1774363f233b6623ef758`. All
modes pass on FS-UAE. Miggy1200 results are in
[board evidence](../hardware-evidence/2026-12-05/README.md).

Upstream suites, rebuilt against this `std`, FS-UAE 68020 with `--warp`,
`should_panic` cases included: all 32 Hunks pass, with the same counts as the
table above (5,694 passed, 0 failed, 6 ignored).

| Hunk | Bytes | SHA-256 | Result | Wall time |
| --- | ---: | --- | --- | ---: |
| `std` unit, one process per test | 2,455,724 | `9fd175a02b6c90cfa333949b9a9eb4d131418f47cba7a2c495a874e1cc10ce80` | 380 passed, 1 ignored | 133 s |
| `coretests` | 3,840,656 | `fe29849af407a26a8acacad6cf0f3a7b2b452de05928149e5d3c36ee5d5dda9d` | 2,997 passed, 2 ignored | 915 s |
| `alloctests` integration | 3,620,640 | `64a99d64aaca8851bef11eae67ea82fab8557783007dc6de7d9f918c0a943536` | 1,503 passed | 242 s |
| `alloctests` unit | 2,137,632 | `a7e217b1fd7dc771f3483c4c02f2cd8fe931e4c43b479c2c7b4316f1fecef10f` | 338 passed | 92 s |

Doctests, FS-UAE 68040: `std` 1,237 passed, 3 failed, 34 ignored; `core`
6,301 passed, 12 failed, 86 ignored; `alloc` 992 passed, 4 ignored. The
fifteen failures are the `random` examples, which need `novusrng.library`.
On 68020, 6,650 of the 6,653 doctest Hunks returned the same code as on
68040. The other three did not return to Shell in the batch run and returned
0 when run alone, which matches the FS-UAE stalls described above.

`inline-fpu` `coretests` on FS-UAE 68040: 2,989 passed, 8 failed, 2 ignored,
the same eight infinity comparisons as before. SIMD: 27 of 27 pass.

Third-party crate suites. The test suites of ten crates were built for the
target and run on FS-UAE as a wider check of `std`: anyhow 1.0.105, bitflags
2.13.2, hashbrown 0.15.5, itoa 1.0.19, memchr 2.8.3, rand 0.9.5, regex 1.13.2,
serde_json 1.0.154, smallvec 1.16.6, and thiserror 2.0.21, 50 test Hunks in
all. On 68040, 47 pass (745 tests). The other three are the `compiletest`
Hunks of anyhow, serde_json, and thiserror: `trybuild` runs `cargo` on the
machine under test, which AmigaOS does not have. On 68020 with `--warp` the
same 47 pass. memchr needs a no-output limit above one hour there: its
`forward_packedpair` test took 62 minutes of wall time run alone, and the
suite (83 passed) reports 24,554 emulated seconds.
Three dependencies have no AmigaOS backend and were patched for this run
only: `getrandom` (0.2, 0.3, 0.4) got a fixed generator, which is not
entropy; `atty` reports "not a terminal"; and benchmark targets were dropped
because `criterion` needs `page_size`. None of this is in the repository.
Unmodified crates that depend on them do not build for the target.

### AmigaOS 2.04 to 3.1 and version queries, 2026-12-06

`std` is required to run on Kickstart 2.04 (V37) and later. `stdcheck` was
run on FS-UAE with Kickstart 2.04 (exec 37.132, A3000 profile), 3.0 (39.47),
and 3.1 (40.10), the last two on the 68020 profile with fast RAM. Four
defects were found and fixed:

- `io::pipe()` did not return on 2.04, 3.0, and 3.1 when no `PIPE:` handler
  is mounted: AmigaDOS put up a "Please insert volume PIPE:" requester. Both
  opens now run inside `without_requesters`, and the call returns an error.
- `fs::remove_dir_all` failed on the 2.04 RAM disk with "object is in use".
  The shared implementation deletes entries while its directory scan is
  open, which that file system refuses. `sys/fs/amigaos.rs` now has its own
  version that finishes the scan first.

Version queries. `std::os::amigaos::version` adds `os()` (the
`exec.library` version), `library(name)` (opens the library with requesters
suppressed, reads version and revision, closes it; `None` when it cannot be
opened), a `Version { major, revision }` type that orders by release, and
the constants `OS_2_04` (37), `OS_3_0` (39), `OS_3_1` (40), `OS_3_1_4` (46),
and `OS_3_2` (47). `stdcheck` prints the exec, dos, and graphics versions
and checks that a missing library gives `None`.

- Child stderr could not be redirected below V47: the NDK 3.2 `dos.doc`
  says `NP_Error` does not work before V47 and `pr_CES` is not filled in, and
  `Command::output()` returned `Unsupported`. Below V47 the child entry stub
  now writes the stream to the child's `pr_CES` itself and clears it at exit,
  and `std` programs take their error stream from `pr_CES`, or from
  `Output()` when it is null. That is the convention C runtimes used before
  `ErrorOutput` existed, so it is not limited to Novus children; only Novus
  children were tested. Every spawn below V47 goes through the entry stub.
- `Command::output()` failed on the 2.04 RAM disk with "object not found":
  its capture directory had a 30-character name. The name is now 27
  characters.

Results on the older ROMs, same abort Hunk on each: default, `core`,
`memory`, `backtrace`, `thread-stress`, `command`, `output`, `spawn`,
`spawn-detach`, `path-search`, and `resident` pass on 2.04, 3.0, and 3.1.
Exit codes reach the 2.04 Shell, and the `locale.library` fallback for V37
works.

The stock 2 MB A1200 profile cannot load `stdcheck` on 3.0 or 3.1: the
loader needs an aligned copy of the image and reports "Novus: cannot
allocate aligned program image" with return code 20. That is a clean
failure, not a defect. (That copy is gone: only the over-aligned data, 10 KB
in `stdcheck`, now moves, in place. `stdcheck` still takes about 2.2 MB.)

Requalification on Kickstart 3.2 with the final source. `stdcheck` Hunks:
abort 1,105,708 bytes, SHA-256
`fd69a5882ce170eadb408185b5c363543848c74742cc8307ab061af182ab82e8`; unwind
1,356,624 bytes, SHA-256
`520082c0fe8033b63cd782a26af842a0c16b2acb09e04ca2445299fca3f428da`;
`inline-fpu` (M68040) 1,104,300 bytes, SHA-256
`15bede901f4ee2eb09537f05557b026613d6931633c5e743ccb28a41e936b57f`. All
modes pass on FS-UAE: abort default, `core`, `backtrace`, `thread-stress`,
`memory`, `command`, `output`, `spawn`, `spawn-detach`, `path-search`, and
`resident`; unwind default, `core`, `unwind`, `backtrace`, and
`thread-stress`; `inline-fpu` default, `core`, `simd`, `memory`, `fpu`, and
`fpubench`. The `inline-fpu` modes ran without warp mode; see the open
defect in [`CPU_PROFILES.md`](CPU_PROFILES.md#inline-fpu-code-6804068060).
These Hunks were not run on Miggy1200.

Upstream suites on FS-UAE 68020 with `--warp`: all 32 Hunks pass, 5,694
passed, 0 failed, 6 ignored, as before. The `std` unit Hunk stalled once in
`fs::tests::copy_file_does_not_exist` (the FS-UAE stall described above) and
passed when run again.

| Hunk | Bytes | SHA-256 | Result | Wall time |
| --- | ---: | --- | --- | ---: |
| `std` unit, one process per test | 2,458,588 | `790823958cdfd5b5a96b0e3901ff54cd47e5df62162c19a71b248c17655ac2c3` | 380 passed, 1 ignored | about 170 s |
| `coretests` | 3,841,560 | `f63a60ef08c886ad84000e92a2941100623865fb7d23132e626bae77b479c027` | 2,997 passed, 2 ignored | 909 s |
| `alloctests` integration | 3,621,560 | `ee51d91dd32cda752b73c1919b1ef4c6fa4771e42d17202df111b602f21d87b0` | 1,503 passed | 241 s |
| `alloctests` unit | 2,138,548 | `6b12fe18456f6bdd2b3e543a4bcf0da527e10894e39c647f5435675488bcec90` | 338 passed | 96 s |

From here on the emulator runs were made on a Linux host (FS-UAE 3.1.66
under Xvfb, the version used on the Mac), several emulators at a time.

Doctests, FS-UAE 68040: `std` 1,237 passed, 3 failed, 35 ignored (the new
ignored one is the `version` module example); `core` 6,301 passed, 12
failed, 86 ignored; `alloc` 992 passed, 4 ignored. The fifteen failures are
the `random` examples, as before. On 68020 all 6,653 doctest Hunks returned
the same code as on 68040; four stalled in the first pass and returned when
run again. `inline-fpu` `coretests` on 68040: 2,989 passed, 8 failed (the
infinity comparisons), 2 ignored. SIMD: 27 of 27. Crate suites: 47 of 50
Hunks pass on 68040 and on 68020; the other three are the `trybuild` Hunks.
The hashbrown `set` Hunk on 68020 was run twice: beside thirteen other
emulators it had not finished after 80 minutes and was stopped; alone it
passed in 22 minutes.

Code generation and runtime tuning, 2026-12-06. After the requalification
above, the M68k backend, the memory routines, the allocator, the default
hasher, `Instant`, and thread-local storage were tuned for speed and size,
and everything was qualified again with the result.

- LLVM M68k: TST, CLR to memory, EXG, and scaled index addressing; compare
  and branch refinements; MOVEM, stack adjustment, zero extension, and
  load-and-store peepholes; copies that keep the condition codes; stack
  alignment 4; frames larger than 32 KB, with offsets built in a scavenged
  address register. Each refinement can be switched off with the hidden
  `llc` option `-m68k-tuning-off=<mask>` (`M68kSubtarget.h`) to find which
  one a miscompile depends on. Tests: `tuning.ll`, `large-frame.ll`,
  `return-value-live.ll`, `copy-preserves-flags.mir`, `CollapseMOVEM.mir`,
  and the `tst-clr-exg-scaled-index` assembler and disassembler tests.
  Realigned frames over 32 KB that need a base pointer are not covered.
- `compiler-builtins`: `memcpy`, `memmove`, and `memset` move 16 bytes per
  loop pass; `memcmp` and `bcmp` are assembly on 68020 and later
  (`smoke/mem68k-vectors.c`). Atomics disable interrupts inline instead of
  calling `Disable` and `Enable`.
- `std`: the small-block allocator and the `Instant` high-water mark use the
  same inline interrupt disable; `Instant::now` opens `timer.device` once
  for the process; `DefaultHasher` is a 32-bit multiply-and-rotate hasher
  on AmigaOS, which is not collision-resistant against chosen keys.
- `amiga-link` TLS: keys index a per-task array; the current task comes
  from `ExecBase` and is cached.
- `crates/Cargo.toml` built workspace code at `opt-level = 2` and
  dependencies at `"s"`. Since 2026-12-08 everything is built at `"s"`,
  with `#[inline(always)]` where a hot loop needs speed (see its comment).

Defects found and fixed during this work, none of them in a committed
compiler or `std`:

- A function's return value could be lost: the RET expansion dropped the
  registers that hold it, so the new load-and-store peephole took the
  register for dead. The return now keeps them (`M68kExpandPseudo.cpp`,
  `return-value-live.ll`).
- The allocator's `deallocate` read the chunk header through a pointer
  LLVM could treat as out of bounds; it now uses exposed provenance
  (`sys/alloc/amigaos.rs`). `stdcheck` `memory` allocates and frees in one
  function to cover it.
- Unoptimized (`dev` profile) builds failed in `compiler_builtins`, because
  `hypotf128` used `core::mem::swap`. It swaps by hand now. A `dev` build
  of a small `std` program builds and runs.
- The `stdcheck` `powi` checks passed constant exponents, which LLVM folds;
  they go through `black_box` now.

Requalification with the tuned toolchain. `stdcheck` Hunks: abort 1,181,196
bytes, SHA-256
`b632a6846014af46c6c10954cc7636dbbd9c8a5743d5e1d8c736423e29719d98`; unwind
1,432,888 bytes, SHA-256
`021d4cbbc36c7b749bf84962a7b259b0bd5ad5c63c19a74b4119b332ee716afc`;
`inline-fpu` (M68040) 1,180,932 bytes, SHA-256
`2e4283fa4c14a61a1ec93dc99661c26dd0222fd57e63d7d2ab51b03acf4c2f05`. They are
larger than before because workspace code is now built for speed. On FS-UAE
all modes pass: abort on Kickstart 3.2 (eleven modes) and on 2.04, 3.0, and
3.1 (eleven modes each); unwind default, `core`, `unwind`, `backtrace`, and
`thread-stress`; `inline-fpu` default, `core`, `simd`, `memory`, `fpu`, and
`fpubench`. On Kickstart 3.0 the `command` mode timed out once without a
Shell result and passed twice when run again.

Upstream suites on FS-UAE 68020 with `--warp`: all 32 Hunks pass, 5,694
passed, 0 failed, 6 ignored, as before: `std` unit 380 passed, 1 ignored
(2,185,212 bytes, SHA-256
`a394904a6476d50113faf8d234b92e50f2bf796c0f1f5327f656b31d6c6a5408`);
`coretests` 2,997 passed, 2 ignored; `alloctests` 1,503 and 338 passed.

Doctests, FS-UAE 68040: `std` 1,237 passed, 3 failed, 35 ignored; `core`
6,301 passed, 12 failed, 86 ignored; `alloc` 992 passed, 4 ignored; the
fifteen failures are the `random` examples, as before. On 68020 all 6,653
doctest Hunks returned the same code as on 68040; one stalled in the first
pass and returned when run again. `inline-fpu` `coretests` on 68040: 2,990
passed, 7 failed, 2 ignored, one failure fewer than before; which test
changed was not identified. SIMD: 27 of 27. Crate suites: 47 of 50 Hunks on
68040 and on 68020, the other three being the `trybuild` Hunks.

These runs were made on a second Linux host through a launcher that copies
the emulator's files to the host and back. The `std` unit Hunk first
reported 0 of 381 tests: the launcher copied a stale completion marker back
after the runner had deleted it. The launcher was corrected and the Hunk
run again for the result above. The launcher is not in the repository.

Open after this work:

- Stack overflow detection. Since 2026-12-07 the main thread and spawned
  threads default to 256 KB (they were 64 KB and 32 KB), `--stack=BYTES` at
  link time sets the main thread's, and Rust functions check the stack on
  entry (see "Stacks" in `README.md`). `stdcheck` runs a 150 KB frame on both
  kinds of thread, and `--novus-stack-overflow [thread]` recurses until the
  check ends the program: both report the overflow and exit 20 on FS-UAE
  68020. A build with `-Ctarget-feature=-stack-check` passes the default
  `stdcheck` run. Not run on Miggy1200. Still unchecked: C and assembly code,
  dynamic stack allocations, and Rust code outside a `std` program, where a
  failed check is an unhandled TRAPV. The `heapless`, `arrayvec`, and
  `miniz_oxide` tests that overflowed the old defaults have not been rerun.
- Static constructors (`inventory`, `ctor`, `linkme`) are not verified on
  this target.
- Miggy1200 has not run the tuned `stdcheck` Hunks. It has run a program
  built with the tuned toolchain: the Z-machine interpreter in
  [board evidence](../hardware-evidence/2026-12-06/README.md).

## Function status for OS-backed APIs

`Implemented` means target backend exists and cited tests cover the listed behavior;
it does not certify every input. `Conditional` means an installed OS service or
specific argument decides availability. `Unimplemented` means the backend
returns `io::ErrorKind::Unsupported` rather than panicking or silently weakening
Rust's contract. `Unverified` means a public API compiles but lacks native
evidence. `Open defect` means behavior failed; it must not be described as an
intentional unsupported API. Rustdoc marks directly unsupported public methods
or their module with `AmigaOS: unimplemented`.

| Module | Functions or behavior | Status | Evidence or reason |
| --- | --- | --- | --- |
| `env`, `path` | `args_os`, `vars_os`, `var_os`, `set_var`, `remove_var`, `current_dir`, `set_current_dir`, `current_exe`, `temp_dir`, `home_dir`, path resolution | Implemented | Selected `stdcheck` and upstream `env`/`path` tests; unusual assigns and volumes remain unverified. Every thread, worker and bare Exec task sees one environment: the main process's local variables as the program started, under every `set_var`/`remove_var` made on any thread, over the global `ENV:` variables. Their processes are made with `NP_CopyVars` off, as a copy that fails loses the process on 3.2 (`OS_DEFECTS.md`). Limitation: the main thread reads its process's variables as they are now, so a variable it changes through dos.library directly is seen by it and the commands it starts, not by other threads. `stdcheck` env runs a child whose process has a local variable before it starts, and the parent's alias and binary variable with application `lv_Flags`, which the child finds as they are in the parent: a thread sees the variable and variables set before and after the spawn, the main thread sees one the thread set, and the Shell's `Set` and `Alias` started as commands on both threads list all four and the alias; passes FS-UAE 68020 (3.2), not yet run on Miggy1200. Startup arguments are readable from bare Exec tasks; DOS-only directory operations return `Unsupported` there. Bare-task checks pass FS-UAE 68020/40 and Miggy1200. A Shell command runs in the Shell's process, so `set_var` and `remove_var` on the main thread record each local variable's earlier value and put it back when the program ends, however it ends; the requester window and a scoped current directory changed inside a `std` call are put back if the program ends inside the call. The `stdcheck` exit group checks this by running itself in its own process; not yet run on FS-UAE or Miggy1200. |
| `ffi` | `OsStrExt::from_bytes`/`as_bytes`, `OsStringExt::from_vec`/`into_vec` | Implemented (unstable) | Reuses Rust's byte-backed `OsStr` extension. Upstream `std::ffi` passed 19 cases on FS-UAE 68020; a raw-byte filename passed FS-UAE 68020 and Miggy1200. Valid UTF-8 names convert to Latin-1 at the OS boundary, so exposed bytes are Rust's internal encoding, not necessarily native bytes. |
| `fs`, `io` | `File::open`, `create`, `read`, `write`, `seek`, `set_len`, `try_clone`, file locks; `read_dir`, `create_dir_all`, `remove_file`, `copy`, soft links, metadata modification time | Implemented | Upstream filesystem and stdio unit groups plus focused sparse-seek and link probes. |
| `fs`, `io` from bare Exec tasks | New path-based filesystem operations; stdin, stdout, stderr; terminal detection | Conditional | DOS I/O requires a DOS Process. New path operations and stdio return `Unsupported` on bare tasks; `is_terminal` returns false. Focused bare-task checks pass FS-UAE 68020 and Miggy1200. Moving an existing `File` or `ReadDir` into a foreign bare task remains unverified. |
| `fs` | `Metadata::accessed`, `Metadata::created` | Unimplemented | AmigaDOS stores neither timestamp. Each returns `Unsupported`. |
| `fs` | `File::sync_all`, `File::sync_data` | Conditional | `Flush`, then `ACTION_FLUSH` to the file's handler, which replies after writing its buffers. A handler without that packet returns `Unsupported`. Passes `stdcheck` on FS-UAE 68020 against the emulator's directory filesystem; FFS, `RAM:`, and Miggy1200 remain unverified. |
| `fs` | `File::create_new`, `OpenOptions::create_new(true)` | Implemented | `Open` cannot refuse an existing name, but `Rename` never overwrites and a handler runs it as one packet. An empty file is created under a temporary sibling name (`rsTTTTTTTTNNNNNNNN.new`) and renamed into place, then opened. An eight-thread race for one name yields exactly one winner and no leftover temporary on FS-UAE 68020. `File::open` dispatches to it inline, so a program that never asks for `create_new` does not link it (4K less in `showcase/zmachine`); one non-generic `call_path` resolves soft links for every path call. Eight-group `stdcheck`, backtrace, unwind and `launchprobe` passed on FS-UAE 68020 after that change. Limitation: a crash between create and rename leaves an empty temporary file; another process can delete the new file before it is reopened. |
| `fs` | `OpenOptions::append(true)` | Implemented, best effort | AmigaDOS has no append mode. Each write seeks to end of file first, under the lock shared by a `File` and its clones, so their records cannot interleave (four-thread check on FS-UAE 68020). Limitation: a separately opened handle or another process can write between the seek and the write. |
| `fs` | `fs::rename` onto an existing file | Implemented, best effort | `Rename` never overwrites. The old file is renamed to a backup sibling (`rsTTTTTTTTNNNNNNNN.old`), the source renamed into place, and the backup deleted (delete protection is cleared first); a failed second step restores the old file. Limitations: not atomic, the destination name is briefly absent, and a crash can leave the old contents under the backup name. A destination open elsewhere returns `ResourceBusy` with nothing changed. A directory cannot replace a file (`NotADirectory`). `fs::rename` with an absent destination and unstable `rename_noreplace` use one `Rename`. |
| `fs` | `File::set_times`, `fs::set_times`, `fs::set_times_nofollow`, `fs::set_permissions_nofollow`, `fs::hard_link` | Conditional | Modification time and ordinary-file operations work. Access-time updates, symlink metadata updates, and hard-linking a soft link return `Unsupported`. |
| `fs` | `fs::read_link` | Conditional | Works when the containing filesystem provides `ReadLink`; otherwise returns `Unsupported`. The public method carries an AmigaOS rustdoc status marker. |
| `fs::Dir` (unstable) | `Dir::open`, `open_with`, `open_for_traversal`, `try_clone`, `self_metadata`, relative open/metadata/create/remove/rename | Conditional | Native AmigaDOS lock owns directory identity; `DupLock` clones it and scoped `CurrentDir` resolves relative operations. Read and traversal modes work; directory write, append, create, and truncate modes return `Unsupported` and have `AmigaOS: unimplemented` rustdoc. `stdcheck` covers wrong-type rejection, options, clone lifetime, worker use, cwd restoration, and relative operations. Concurrent directory moves and alternate handlers remain unverified. |
| `io::pipe` | `pipe`, child stdin/stdout/stderr capture | Conditional | Upstream parent-child pipe test passes FS-UAE 68020/40 and Miggy1200 with `PIPE:` available. Other installations remain unverified. |
| `net` | `TcpStream`, `TcpListener`, `UdpSocket` IPv4 I/O and options; DNS and `hostname` | Conditional | Requires compatible `bsdsocket.library`; FS-UAE and Miggy1200 Wi-Fi probes pass. Missing library returns `Unsupported`. |
| `net` | IPv6 bind/connect and all `*_v6` socket options and multicast methods | Unsupported by decision | Current Amiga socket backend supports IPv4 only; returns `Unsupported`. IPv6 address values and parsing remain implemented. |
| `net` | `TcpStream::set_linger`, `linger` | Conditional | `set_linger` returns `Unsupported` for subsecond duration or when socket stack cannot preserve requested linger duration; the public method carries an AmigaOS rustdoc status marker. |
| `process` | `Command::spawn`, `status`, `env`, `current_dir`; `Child::wait`, `try_wait`, `id` | Implemented | Native process, path search, pipe, and child-environment probes. Bare Exec tasks receive `Unsupported` before DOS process launch, verified FS-UAE 68020/40 and Miggy1200. |
| `process` | `Command::output` | Conditional | Separate stderr capture needs AmigaDOS V47; older versions return `Unsupported`. V47 passed native probes. |
| `process` | `Command::env_remove`, `env_clear` | Implemented, best effort | A child gets no OS copy of its parent's local variables (`NP_CopyVars` off: a copy that fails loses the child, `OS_DEFECTS.md`); it sets the program's local variables and aliases itself before the command runs, with their types and `lv_Flags`: started on the main thread, the main process's as they are then, elsewhere as the program started, then every `set_var`/`remove_var` on top. Entries marked `LVF_IGNORE`, which dos.library does not find, are not given. A child that cannot set them fails to start and loses nothing. `env_remove` deletes the child's variable; `env_clear` starts the child with none, then applies explicit `env` values. Limitation: global `ENV:` variables are files shared by every process and stay visible to the child. A removed or cleared `PATH` is not searched. `stdcheck` inheritance, removal, clearing, and clear-then-set checks pass FS-UAE 68020. |
| `process` | `Child::kill` | Implemented, best effort | AmigaOS cannot terminate a task. `kill` sends Ctrl-C (`SIGBREAKF_CTRL_C`) and returns `Ok`; a finished child is left alone. Limitation: a child that never checks for Ctrl-C keeps running, so a following `wait` blocks until it exits by itself. A Rust child built with this `std` exits with code 5 at its next poll point (see Ctrl-C row). A sleeping child and a child blocked in `join` exit on `kill`; a child that called `set_break_exit(false)` and polls for itself exits with its own code. FS-UAE 68020, 68040, and 68060, and Miggy1200. |
| `process` | Ctrl-C (`SIGBREAKF_CTRL_C`) | Implemented, best effort | AmigaOS cannot interrupt a program; Ctrl-C only sets a signal on the main thread. `std` checks it on the main thread in `thread::sleep`, in every blocking wait (`join`, `Child::wait`, locks, condition variables, channels), and after each DOS read or write. It then prints `***Break` and exits with code 5 (`RETURN_WARN`) like `process::exit`: `std::os::amigaos::process::at_exit` callbacks run, destructors do not. Limitations: a loop that reaches none of those points is not interrupted; a console read returns only when its line is entered. `std::os::amigaos::process::set_break_exit(false)` turns this off for programs that wait for the signal themselves. Cost: one `SetSignal` call per check. |
| `fs`, `net`, `process`, `env` | DOS handles, locks, sockets and launch resources when the program ends without dropping their owners | Implemented | A program can end by panic, `process::exit` on any thread, allocation failure, Ctrl-C or a CPU exception without running destructors. Each owner lists what it holds in a node inside its own heap state, made before the resource, and unlists it when dropped: a `File`'s handle, a `ReadDir`'s or `Dir`'s lock, a lock held inside a `fs` or `env::current_dir` call, a `std::net` socket between calls, and the segments or resident use and directory locks of a `Command::spawn` until `CreateNewProc` takes them. The exit path gives back what is still listed after other threads and children have stopped and before the heap is freed. Cost: one Forbid/Permit pair to list and one to unlist. The `stdcheck` exit group ends a child holding a written `RAM:` file, a `ReadDir` and a `Dir` once per way (panic, exit, allocation failure, Ctrl-C) and checks the file can be deleted, both directories locked exclusively and memory returned; passes FS-UAE 68020, not yet run on Miggy1200. Limitations: a socket inside a `bsdsocket.library` call when an allocation fails there leaves that call's library base open, with the socket in it; no native check ends a program holding a socket (the `stdcheck` network check passes FS-UAE `bsdsocket.library` emulation with the change). |
| `thread`, `sync`, `time` | `spawn`, `join`, TLS, locks, channels, `available_parallelism`, `sleep`, `Instant::now`, `SystemTime::now` | Implemented | Native probes and selected upstream suites. A thread's process gets no copy of the local Shell variables (`std::env` gives it the program's): on 3.2 a copy that fails loses the process and its stack. With a local variable too large to copy, a thread and an `amiga-core` worker start and lose 0 bytes (`stdcheck` memory, FS-UAE 68020); before, each failed and lost 65,808. A foreign DOS `NP_Entry` process waits through a 60 ms condition-variable timeout on FS-UAE and Miggy1200. Bare Exec-task spawn/join, sleep, condition-variable timeout, timed notification, and wall-clock read pass FS-UAE 68020/40 and Miggy1200. Earlier bare sleep checks also passed 68030/60. |
| `thread`, TLS | Multiple linked `std` copies sharing an Amiga task | Implemented | One process-wide TLS registry owns keys and destructors across linked copies. Worker test initializes both copies' TLS and verifies both destructors on FS-UAE 68020 and Miggy1200; both return to Shell. |
| `random` | `SystemRng` | Conditional | Uses optional `novusrng.library` and Miggy1200 entropy provider; returns a clear error if provider is absent. Entropy quality remains unverified. |
| `backtrace`, `panic` | Stack capture, panic diagnostics, unwinding | Conditional | Main/worker backtrace probes pass. Function names come from `<program>.sym`, which `amiga-link` writes beside each executable (or from an unstripped program file); copy it next to the installed program. It is read only when a backtrace is printed, checked against the loaded hunk sizes so another build's file is ignored, and nothing stays in memory. Without it, frames print as Hunk offsets for `amiga-link symbolize`. No file names or line numbers. A `panic = "unwind"` build walks frames exactly through its unwind tables; a `panic = "abort"` build has none and scans the stack for return addresses, so its trace can include stale callers. CPU-exception crash reports stay offsets-only: the handler must not allocate. Names and exact frames pass `stdcheck` backtrace mode on FS-UAE 68020 for both builds; panic-message backtraces (`RUST_BACKTRACE=1`) use the same resolver but have no dedicated check. `catch_unwind` and `resume_unwind` work in `panic = "unwind"` builds and abort in `panic = "abort"` builds; AmigaOS rustdoc states both. |
| `simd` (unstable) | Portable SIMD, all lane types and operations | Implemented | Compiles to scalar code. Upstream `core_simd` tests on FS-UAE 68040: 27 test Hunks, 17,168 tests passed, 0 failed. |
| `arch` | CPU-specific intrinsics | Unimplemented | `core::arch` has no m68k module; there are no 68k vector instructions to expose. |
| `autodiff` (unstable) | `autodiff_forward`, `autodiff_reverse` | Unsupported | Needs the Enzyme LLVM plugin, which this toolchain does not build. Use fails at compile time with `autodiff backend not found in the sysroot`. |
| `offload` (unstable) | `offload`, `offload_kernel` | Unsupported | GPU offload needs LLVM's offload runtime and an accelerator; neither exists for AmigaOS. `-Zoffload` has no m68k device runtime. |

Fresh CPU-selected `stdcheck` Hunks with the expanded portable SIMD check pass
both focused `simd` and full eight-group suites on matching FS-UAE 68020 and
68060 profiles. The M68020 Hunk also passes focused `simd` and the full suite
on Miggy1200, returning to Shell without Guru; see
[hardware evidence](../hardware-evidence/2026-12-03/README.md). M68020 Hunk: 968,092 bytes, SHA-256
`5f4c43f381dfbb7e0348f909af8cfb3c3e6beffc246a64a5182c514e1cfe5851`.
M68060 soft-float Hunk: 979,492 bytes, SHA-256
`cb38d1e600def8c274d01e26cc1b89b9ae283cbb54d95e510a387d421d616256`.
These tests cover scalar fallback behavior for the named SIMD operations;
they do not establish vector hardware instructions or speedups.

The next `stdcheck` probes safe four-lane gather and scatter, including an
out-of-bounds index and a disabled lane. Fresh M68020 (968,940 bytes, SHA-256
`75fc9ab55ba3d5fad3218b05cb9bab2af1cdeb1300a3ba8cf22976cb2ba9e37e`)
and M68060 soft-float (980,340 bytes, SHA-256
`b82bd89163dc5b21f1441d891c31ed6f0d4661951a849651a309ff9ec1e3c73f`)
Hunks passed focused SIMD and full eight-group suites on matching FS-UAE
profiles. The M68020 Hunk also passed both runs on Miggy1200 and returned to
Shell without Guru; see [hardware evidence](../hardware-evidence/2026-12-03/README.md).
This tests named memory-index safety behavior, not all portable SIMD methods
or CPU-specific vector instructions.

The safe `amiga` SDK now exposes runtime Exec CPU/FPU classes, `AvailMem`
snapshots for chip and fast RAM, and graphics.library native-chipset and
registered non-native display-mode queries. These are separate from Rust's
compile-time CPU selection. Focused probes passed FS-UAE 68020/30/40/60 and
Miggy1200; the same Hunk passed the full suite on FS-UAE 68020 and Miggy1200.
See [native evidence](../hardware-evidence/2026-12-03/README.md). Apollo 68080
has no distinct standard NDK CPU flag; Exec reported M68040 under FS-UAE's
68060 profile. The cause of that underreporting remains unverified.
Installed RTG hardware without
registered display modes is not detectable through the mode database alone.

The 2026-12-02 status probe checks IPv6 TCP bind/connect and UDP bind return
`Unsupported` with an IPv6 message, and `thread::available_parallelism()`
returns one logical CPU. The changed `stdcheck` Hunk passed FS-UAE 68020
`network`, `network-absent`, and the full suite. Miggy1200 passed the network,
time, and full eight-group checks; each returned to Shell without Guru.
Screenshots and Hunk hashes are in
[`hardware-evidence/2026-12-02/README.md`](../hardware-evidence/2026-12-02/README.md).

Roadshow's `bsdsocket.library/WaitSelect` Autodoc says callers can supply
larger descriptor bitsets than the default 256-bit `fd_set`. The backend now
uses stack storage through descriptor 255 and fallible allocation above that;
allocation failure returns `OutOfMemory`. Existing network and full-suite
checks pass on FS-UAE 68020 and Miggy1200. Neither stack yielded a descriptor
above 255, so the larger-set path has no native execution evidence yet.

The earlier 1,821,064-byte upstream `std` unit Hunk (SHA-256
`6e99ebe3303daa654e88d5ab205b4b59791044da0cc1b49f3e264157bee557ed`)
could print `ok` then stall during process exit. Its two linked `std` copies
each owned TLS keys, destructors, and controls on the same Exec task. The
process-wide TLS registry and owned-control lookup fix that cause. A fresh
1,819,740-byte unit Hunk (SHA-256
`b15a577bce102ea011db79919e3dd4cae6d70c90b4110f9d6d188f7ca1ed40ff`)
passed the linked-copy destructor test, 21 time-related tests, and all 37 TCP
unit tests on FS-UAE 68020; each run returned to Shell. The linked-copy test
also passed and returned on Miggy1200. A separate test-compatibility limit
remains: Miggy1200's installed lwIP `bsdsocket.library` accepts binding a
nonlocal IPv4 address, unlike the FS-UAE socket stack. The upstream
`net::tcp::tests::bind_error` assertion cannot be used on that stack.

Target-specific backends are selected for allocation, arguments, environment,
filesystem, I/O errors and terminal detection, networking, pipes, paths,
randomness, stdio, synchronization, threads/TLS, and time. `process` uses its
shared `unsupported.rs` implementation with Amiga-specific spawn/output/status
branches. Generic Rust modules compile as part of `std`, but compile success
does not prove every public method works on Amiga hardware.

M68k LLVM previously lowered `f128::sqrt` and rounding to `sqrtl` and `rintl`,
which are not binary128 runtime symbols. Its target lowering now selects
`sqrtf128`, `rintf128`, and related binary128 names supplied by
`compiler_builtins`. A compiler regression checks six generated libcall names.
Earlier expanded `stdcheck` Hunks passed the complete default suite on
FS-UAE with M68020-, M68030-, M68040-, and M68060-selected builds; an
M68080-selected build also passed a 68060 compatibility profile before wide
multiplication became CPU-specific. These are
functional checks, not measured CPU-specific gains. FS-UAE 68020 and 68040
also passed bit-precision `f128::sqrt` and fused `mul_add` checks beyond `f64`
precision. A Linux-built `stdcheck` Hunk passed its default suite on FS-UAE
68020. Clang now accepts `__float128` for M68k C, and binary128 calls in both
C-to-Rust and Rust-to-C directions pass on `vamos` 68020/68040, including a
value beyond `f64` precision. All five CPU selections link that mixed Hunk on
Mac and Linux. `f128::sin` and `f128::cos` now link to binary128 runtime
implementations. Six reference inputs, including 2^16383, pass on FS-UAE
68020 and 68040 without narrowing to `f64`. `f128::tan` uses the same
binary128 range reduction and a binary128 kernel; six reference inputs plus
the rounded binary128 value of pi/2 pass on FS-UAE 68020 and 68040.
`f128::exp` uses a binary128 FreeBSD kernel and passes ten reference values
covering normal and subnormal output plus finite overflow/underflow bounds on
FS-UAE 68020 and 68040. `f128::exp_m1` uses that kernel outside a small
interval and a full-precision polynomial near zero; eleven reference values,
signed zero, NaN, and infinities pass on FS-UAE 68020 and 68040. Binary128
`ln` and `ln_1p` share an atanh kernel and pass eleven and ten reference values;
`log2` and `log10` pass ten each on FS-UAE 68020 and 68040. Checks include
near-one precision, smallest subnormal input, exact powers of two in `log2`,
and exact `log10(10)`. `exp2` uses binary128 `exp` with exact integer scaling;
ten reference values, subnormal output, and finite overflow boundaries pass
FS-UAE 68020 and 68040. Binary128 `sinh`, `cosh`, `tanh`, `asinh`, and `acosh`
now use full-precision exponential, logarithm, and square-root kernels.
Twenty-one mpmath reference cases pass within 16 ULP on matching FS-UAE
68020/30/40/60 profiles, including tiny values, `acosh(1+2^-100)`,
`2^1000`, and finite values near hyperbolic overflow. Signed zero, domain,
NaN, and infinity cases also pass. Apollo 68080 links but has no native run.
Binary128 `cbrt` starts from a scaled `f64` estimate and refines at binary128
precision; `hypot` uses a scaled binary128 square root. Fourteen mpmath
reference cases pass within 16 ULP on FS-UAE 68020/30/40/60, including
subnormal and near-overflow inputs.
Binary128 `powf` now uses a Rust port of
[FreeBSD's binary128 power kernel](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/ld128/e_powl.c).
One hundred thirty-three mpmath reference cases pass within 16 ULP on FS-UAE
68020/30/40/60, including fractional exponents, bases adjacent to one,
subnormal input, and near-overflow input. Generated test inputs cover normal,
near-one, extreme, subnormal, and negative-base ranges. NaN, infinity,
signed-zero, and domain cases also pass.
`atanh` now uses one sign-symmetric formula for `f16`, `f32`, `f64`, and
`f128`, preserving finite results one representable value above `-1`.
Three binary128 mpmath references, signed zero, domain, and infinity cases
pass on FS-UAE 68020/30/40/60.
Shared `powi` now forms the reciprocal before exponentiation for negative
integer powers, retaining representable subnormal results after the positive
power would overflow. Regression checks cover `f16`, `f32`, `f64`, and `f128`
on CPU-selected FS-UAE 68020/30/40/60.
Binary128 `atan` and `atan2` use Rust ports of [FreeBSD's atan kernel](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/src/s_atanl.c),
[atan2 quadrant handling](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/src/e_atan2l.c),
and [binary128 constants](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/ld128/invtrig.c).
Twenty-one `atan` and twenty-five `atan2` mpmath reference cases pass within
16 ULP on CPU-selected FS-UAE 68020/30/40/60. Checks cover reduction
boundaries, all quadrants, extreme ratios, signed zero, subnormals, NaN, and
infinities. The selected 68080 build links but has no native run. Miggy1200
was unreachable during this qualification, so these functions have no new
hardware result.
Binary128 `asin` and `acos` share a Rust port of [FreeBSD's asin kernel](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/src/e_asinl.c),
[acos kernel](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/src/e_acosl.c),
and binary128 rational coefficients. Twenty-one paired mpmath reference cases
pass within 16 ULP on CPU-selected FS-UAE 68020/30/40/60, including values
adjacent to branch thresholds and ±1. Signed zero, subnormal, domain, NaN,
and infinity checks pass. No Miggy1200 run of these new functions exists yet.
Binary128 `erf` and `erfc` use a positive series near zero and [NIST's
continued fraction](https://dlmf.nist.gov/7.9.E1) for the complementary tail.
Thirty paired mpmath reference cases pass within 16 ULP on CPU-selected
FS-UAE 68020/30/40/60, including signed inputs, smallest subnormal, and
near-underflow `erfc(106.6)`. Exact checks cover the last nonzero subnormal
at `erfc(106.9)` and zero at `erfc(106.95)`. The continued fraction can require up to
800 binary128 divisions near 1.25; speed and binary size have not been
benchmarked. The 68080-selected Hunk links but has no native run. Miggy1200
refused connection during this check.
Binary128 `ln_gamma` uses a Rust port of [FreeBSD's signed log-gamma kernel](https://github.com/freebsd/freebsd-src/blob/main/lib/msun/ld128/e_lgammal_r.c).
`gamma` uses a direct Rust port of [Arm's binary128 gamma kernel](https://github.com/freebsd/freebsd-src/blob/main/contrib/arm-optimized-routines/math/tgamma128.c),
including its [binary128 coefficients](https://github.com/freebsd/freebsd-src/blob/main/contrib/arm-optimized-routines/math/tgamma128.h).
Exponentiating `ln_gamma` missed the gamma reference by 85 ULP at 41.125,
so `gamma` uses its own range reduction and polynomial. Thirty-nine mpmath
reference pairs pass within 16 ULP on CPU-selected FS-UAE 68020/30/40/60,
covering positive and negative values, negative poles approached from both
sides, the gamma minimum, large finite values, and inputs adjacent to one.
Poles, signed zero, NaN, and infinities have separate checks. The 68080-selected
Hunk links but has no native run. Miggy1200 refused port 80, so these symbols
have no real-hardware result yet.
`f16`, `f32`, and `f64` `gamma`/`ln_gamma` now have native checks for negative
half-integer values, signed log results, integer factorial, negative poles,
signed zero, and NaN. The full `stdcheck` suite with these checks passes
CPU-selected FS-UAE 68020/30/40/60. These methods remain unstable behind
`float_gamma` for `f32`/`f64` and `f16` for half precision.

LLVM M68k now selects the 68020/30/40 and Apollo 68080
32-by-32-to-64-bit `mulu.l`/`muls.l` instructions for wide integer
multiplication. The 68000 and 68060 selections retain `__muldi3` because the
[68060 traps on 64-bit multiply](https://www.nxp.com/docs/en/data-sheet/MC68060UM.pdf).
[Apollo documents 68080 hardware support](https://wiki.apollo-computer.com/doku.php?id=apollo_core%3Astart).
Assembler encoding and disassembly match the [Motorola instruction
format](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf).
Runtime-sourced signed and unsigned 64-bit multiplication passes the full
`stdcheck` suite on FS-UAE 68020, 68030, 68040, and 68060. The 68080-selected binary is no
longer suitable for a 68060 compatibility run when it contains wide multiply.
LLVM also uses the 32-bit-dividend `DIVSL.L`/`DIVUL.L` forms for 32-bit division
and remainder on 68020/30/40/60/80, merging quotient and remainder into one
instruction when both are needed. Runtime sourced negative, `i32::MIN`, and
`u32::MAX` cases pass the full `stdcheck` suite on matching FS-UAE
68020/30/40/60 profiles. 68080 execution remains unqualified.

The 64-bit divide helper now uses the 64÷32 `DIVU.L` form on M68020/30/40
and Apollo M68080, with the existing software path on M68060. The
[M68040 manual](https://www.nxp.com/docs/en/reference-manual/MC68040UM.pdf)
specifies the instruction; the [M68060 manual](https://www.nxp.com/docs/en/data-sheet/MC68060UM.pdf)
lists it as an unimplemented integer instruction, while
[Apollo lists 68080 support](https://wiki.apollo-computer.com/doku.php?id=apollo_core%3Astart).
LLVM rejects the form for M68000 and M68060. Rust exposes `apollo-68080`
to select the matching compiler-builtins path. The linked `u64_div_rem`
helper fell from 782 to 276 bytes on M68020; M68060 retains the 782-byte
software helper. Runtime-sourced signed and unsigned 64-bit quotient and
remainder cases pass full `stdcheck` on FS-UAE 68020/30/40/60. The changed
M68020 `stdcheck` passed all eight runtime groups on Miggy1200 and returned to
Shell without Guru. Apollo runtime remains unqualified.

CPU codegen probe: `-mcpu=M68020` and `-mcpu=M68040/M68060/M68080` all lower
basic `f64` add/multiply to `__adddf3`/`__muldf3` calls. LLVM's M68k target
declares FPU features for 68040 and later but does not register floating-point
value classes in `M68kISelLowering`, so CPU selection does not yet turn those
operations into FPU instructions. Hardware FP lowering and native ABI/precision
qualification are open; `f128` must remain full-precision software arithmetic.
A diagnostic attempt to register f32/f64 classes alone failed with
`unable to allocate function argument #1` and `Cannot select` for f64 memory
stores. It was reverted; calling convention and FP memory/arithmetic patterns
must be implemented together before enabling hardware FP codegen.
LLVM's assembler now accepts single-precision `FMOVE` between FPU registers
and stack-relative or predecrement memory. Encodings for load/add/store match
GNU m68k assembler byte for byte; an isolated FPU add returns the expected
value under Vamos 68040. The linker now supplies `__addsf3` with a runtime
Exec FPU check. Normal finite `f32` inputs and results use `FMOVE.S` and
`FADD.X` on an installed FPU; zero, subnormal, infinity, and NaN cases use
the original `compiler_builtins` software implementation. The helper saves
and restores FPCR/FPSR and tail-branches to the software routine so its C ABI
stack arguments remain intact. `stdcheck` compares 4,292 edge and generated
additions bit for bit with that software routine. Fresh CPU-selected Hunks
passed all eight runtime groups on FS-UAE 68020 and 68030 (software), 68040
(integrated FPU), and 68060 (software: this FS-UAE profile reports no FPU). The 68020
Hunk (992,468 bytes; SHA-256
`9c94c8e3ba49edda4428b8f2a16e67fcd861409be4179ff64a202c4726fccbee`)
also passed on Miggy1200 without Guru; see
[`hardware-evidence/2026-12-04`](../hardware-evidence/2026-12-04/README.md).
This qualifies one software-ABI addition helper, not general floating-point
codegen, speed, 68881/68882 or 68060 FPU behavior, or all IEEE-754 cases.
The same runtime-gated assembly path now covers `__mulsf3`. Addition and
multiplication occupy separate linker sections, so unused operations leave
no helper in a program: a fresh `cli-stub` ELF has neither symbol. `stdcheck`
compares 4,292 operand pairs for each operation against compiler-builtins,
including zero, subnormal, infinity, and NaN cases. Fresh CPU-selected Hunks
pass all eight runtime groups on FS-UAE 68020/30/40/60; the 68040 profile
reports an integrated FPU, while the 68060 profile reports none. This extends
functional coverage to finite normal `f32` products, not to `f64`, division,
full LLVM floating-point lowering, or a measured speed gain.

Upstream `coretests` exposed a second compiler issue: its `compiler_builtins`
archive contributed a local software `__mulsf3` that bypassed the linked FPU
helper. The AmigaOS m68k archive no longer defines `__addsf3` or `__mulsf3`; it keeps
distinct software fallbacks, and `__subsf3` calls the linked addition symbol.
The rebuilt `coretests` ELF has one global 134-byte helper per operation and
no local `__mulsf3`. Its 378 `num::floats` cases pass FS-UAE 68020 and 68040
and Miggy1200. `stdcheck` now compares 4,292 pairs each for addition,
subtraction, and multiplication. The final CPU-selected Hunks pass all eight
runtime groups on FS-UAE 68020/30/40/60, and the M68020 Hunk passes on
Miggy1200. The compiler-builtins symbol change is limited to AmigaOS m68k,
preserving other m68k targets.
See the [hardware record](../hardware-evidence/2026-12-04/README.md). This
checks symbol selection and those results; it does not prove a speed gain.

Network provider qualification uses the installed system stack. FS-UAE's
emulated `bsdsocket.library` passes socket tests; the Miggy1200 network ADF
installs its own 68020 library with `miggy1200netdev.device` and stack startup.
Copying only that Miggy library into bare FS-UAE leaves stack initialization
waiting for its hardware driver. The test runner can stage a real library via
`NOVUS_BSDSOCKET`, but it cannot supply a missing device or stack setup.

The A1200 `nslookup` preview exposed a size and startup performance gap, not
a functional socket failure. Its `std::net` Hunk is 148,968 bytes, versus
16,908 bytes for optimized native C. ELF inspection found 112,006 bytes of
text and 18,408 bytes of read-only data, including reachable `std` socket,
panic, backtrace, demangler, and filesystem-path code. An abort-only
`-Zbuild-std` variant did not reduce the Hunk. Removing useful panic function
names saved size but weakened diagnostics, so that experiment was reverted.

The SDK now exposes tracked UDP sockets through safe `amiga::net`, alongside
its existing tracked TCP sockets. A `#![forbid(unsafe_code)]` `no_std`/`alloc`
port with the same DNS parser uses the compact runtime and produces a
25,908-byte Hunk. Its `WaitSelect` path passes a signal mask, so Ctrl-C can
interrupt a pending socket wait. On Miggy1200, UDP, truncated UDP to TCP,
NXDOMAIN, invalid input, DHCP DNS discovery, and cancellation passed without
a Guru. The board's bundled lwip-amiga `bsdsocket.library` provides socket
and DNS-list vectors; Roadshow is not required. The original `std::net` APIs
and semantics remain available. Size, EClock timing, limitations, and native
evidence are in the A1200 repository's `docs/nslookup-size-performance.md`.

Next qualification work: run upstream `std` and panic-specific `core`/`alloc`
tests on FS-UAE, add focused probes where OS behavior differs, then repeat changed
executables on Miggy1200. Keep CPU tuning and native 68030/40/60/80 gates
separate from functional compatibility.

Upstream `alloctests` lists 1,503 tests and benchmarks in the release Hunk.
Amiga-specific sort lengths keep the upstream cases within practical target
memory. FS-UAE integration runs used 64 MiB Zorro III RAM; the same full Hunk
also passed on Miggy1200 with about 20 MiB Fast RAM. The initial full run found
that AmigaDOS Hunk loading broke 64-byte alignment of a `ThinBox` trait-object
constant. `llvm-amiga-hunk` now records image relocations, and executable
startup copies images needing more than 8-byte alignment into aligned Exec
memory. `thin_box::align64zst` passes FS-UAE 68020/30/40/60; the full
`alloctests` run passed 1,239, failed 0, ignored 144, and filtered 120 on
FS-UAE 68040 in 168.69 seconds. Rebuilt `coretests`, which stays on the normal
startup path, passed 55 pointer-filtered tests on FS-UAE 68020.

Upstream `str::utf8_char_counts` originally scanned about 1.47 GB across
near-identical 65,536-character lengths and eight padding lengths on each side.
FS-UAE 68020 passed 900 alloc integration cases, then spent over 46
minutes on this one case without a failure. Disassembly of `Chars::count` shows
four 32-bit words processed per loop, so this was a test workload limit, not an
observed byte-by-byte compiler lowering. The Amiga test now keeps one 65,536
repetition and padding lengths 0–3, covering every 32-bit alignment for all
five ASCII and multibyte templates. The fresh 2,966,308-byte Hunk (SHA-256
`05600c3fa2a7eb538974142ce3ef1dd3676e652b7d831ba9d5ce108e80ec8c45`)
passed this focused case on FS-UAE 68020 in 95.74 seconds. Its full integration
suite passed on FS-UAE 68040 in 35.73 seconds and FS-UAE 68020 in 1,469.66
seconds: 1,239 passed, 144 ignored, 120 panic-abort cases filtered, no
failures on each CPU. The 68020 result is one full Amiga boot, not a stitched
set of focused runs.
The same Hunk passed nine focused integration groups on Miggy1200: 661 passed,
zero failed, 28 ignored across separate `arc`, `rc`, `boxed`, `thin_box`, `vec`,
`vec_deque`, `string`, `slice`, and `str` runs. The `str` group includes
`str::utf8_char_counts`, which also passed alone (one passed, 1,502 filtered).
The non-`sort` selection then passed 913 cases in one process. Finally, all
326 runnable `sort` cases passed in a focused run, and the full integration
selection passed in one Miggy1200 process: 1,239 passed, zero failed, 144
ignored, 120 panic-abort cases filtered. Each run returned to Shell without
Guru. See [hardware evidence](../hardware-evidence/2026-12-03/README.md).

Upstream `std` integration tests run through
[`smoke/upstream-std-tests`](smoke/upstream-std-tests/Cargo.toml). Fresh
68020-targeted synchronization and thread-local Hunks passed FS-UAE 68020 and
Miggy1200: 287 synchronization tests passed (44 ignored, 3 panic cases
filtered), and all 12 thread-local tests passed. The synchronization and
thread-local suites previously passed on FS-UAE 68040. Fresh time and path
Hunks passed all 14 time tests and 31 path tests (1 panic case filtered) on
both FS-UAE 68020 and Miggy1200. Those suites previously passed on FS-UAE
68040 too. Fresh upstream `thread` Hunk passed all 5 tests on FS-UAE 68020
and Miggy1200. The synchronization reader-limit test is ignored on Amiga
because it would require `u32::MAX`
iterations; panic-dependent thread tests are ignored under panic-abort.

Fresh `-C target-cpu=M68060` soft-float builds of the upstream `sync`,
`thread_local`, and `time` integration targets passed matching FS-UAE 68060
profiles: 287 passed/44 ignored/3 panic-abort cases filtered, 12 passed, and
14 passed respectively. Hunk SHA-256 values are
`12c72cd2c11ec88a63da3ff04f829f117230384146f782ae9979607a44d108d7`,
`b2cb31b3d08379714a03f6d7c5a85272da0b7f9a65738339671459e8191f5c26`,
and `463ff697f0d2ba26c9263dbf279e596dcbe56374c258c17a041c08c4711f3a86`.
The synchronization run took 261.76 seconds, including its long timeout
stress cases. These runs qualify selected M68060-compiled stdlib behavior in
the emulator, not physical 68060 hardware or codegen optimality.
The same upstream `sync` selection, freshly built with `-C target-cpu=M68040`,
passed on matching FS-UAE 68040: 287 passed, 44 ignored, 3 panic-abort cases
filtered, zero failed in 261.82 seconds. Its 1,574,356-byte Hunk has SHA-256
`f41a34e3ec5930faade94fb3cb83a4a7a399580c0423f171d44e2bf54b5f60a3`.
This is functional evidence for M68040-selected code, not a speed measurement.

Fresh upstream `env` (6) and `env_modify` (7 passed, one platform ignore)
Hunks passed on FS-UAE 68020 and Miggy1200. Fresh `num` (25) and `error`
(14) Hunks also passed both; FS-UAE 68020 passed bare `create_dir_all` (1).
`env::current_exe` initially failed inside libtest's
worker DOS process, which lacks the main process's program-directory lock.
Thread creation now records the main executable path before workers
start. The upstream `env` suite passes with that fix on 68020 and a
68040-selected build. The two builds are byte-identical, so this test does
not establish CPU-specific optimization.

Eleven more upstream `std` integration targets passed all 18 tests on FS-UAE
68020: builtin clone, equality dispatch, min/max stability, sequence
comparison, array-to-slice coercion, unsized type names, volatile fat
pointers, string allocation/append, enum formatting, `SyncView`
projection, and panic-safety trait bounds. These cover selected generic
behavior; they do not replace module-wide API or target-specific integration
tests.

Fresh upstream `process_spawning::issue_15149` Hunk passed FS-UAE 68020 and
Miggy1200, following an earlier 68040-selected pass. It copies its Hunk to a
new directory, gives `Command`
an explicit `PATH` with a missing first entry and a path relative to its
`current_dir`, and launches the copy by bare name. The Amiga `Command`
backend previously forwarded `PATH` to the child
but searched only the parent's Shell path. The test also sets inherited
`std::env::PATH` and repeats the launch without a per-child override. With
neither value, searches still follow the Shell path. The upstream test uses
a child marker on Amiga so the copied
libtest executable does not recursively rerun its parent test.

Upstream `pipe_subprocess` passed on FS-UAE 68020/40 and Miggy1200. The disposable
Kickstart-only test drive lacks `PIPE:` by default, so the run used local
AmigaOS `C/Mount` and `L/Queue-Handler` files with the documented
Queue-Handler mountlist entry. Without that device, `std::io::pipe()` returns
AmigaDOS error 205 (`object not found`); this is an OS setup dependency, not
an executable crash. Miggy1200 already had a working `PIPE:` service; a fresh
Hunk linked against current `std` passed there and on FS-UAE 68020 without
Guru. [Hardware evidence](../hardware-evidence/2026-12-03/README.md) records
the exact Hunk and ISO hashes.

Direct `cargo test -p std --lib -Z build-std` still fails with E0464:
Cargo builds two `core` metadata candidates in both the checkout and packaged
source workspaces. The standalone integration manifest avoids that collision;
internal `std` unit tests build through `x.py test library/std --stage 1`
with the generated bootstrap config and target tool paths. That produced a
1.7 MiB Hunk listing 381 tests and two benchmarks on FS-UAE 68020.
Individual filesystem and stdio tests passed, but sequential stdio tests
failed on thread-local access: the unit harness links two Amiga `std` copies
sharing one startup hook. The one-runtime `threadcheck` passed 13 checks,
including repeated stdio locks across spawned threads. The FS-UAE runner now
offers `--isolate`, which launches each listed unit test as a fresh Amiga
process. The filesystem group passed 107 tests with one ignored on FS-UAE
68020. The final 29 listed thread tests passed as 24 run and 5 ignored with a
fresh emulator boot per test. All 366 listed non-`should_panic` internal unit
cases have now run on FS-UAE 68020 across a prefix and resumed tail; none
reported a failed assertion. The disposable drive needed AmigaOS `PIPE:` and
`C/Echo` for process tests. A single clean run stalled during
process exit after a passing TCP test; the separately run tail passed 104 cases
with 5 ignored using one emulator boot per case. The unit harness links two
`std` copies, so this is not yet a one-run certification of its exit behavior.

The filesystem unit suite also exposed an upstream test setup using
`create_new(true)` for an EOF check. `std` then returned `Unsupported`, so the
EOF check uses ordinary creation. `create_new` has since been implemented
through a temporary sibling and `Rename`; see function status.
The fork keeps `std::fs::soft_link` non-deprecated on AmigaOS because it is the
available portable-Rust entry point for both file and directory links there.
The upstream EOF and exclusive-create contract tests passed individually on
FS-UAE 68020. Symlink timestamp cases returned `Unsupported` for AmigaOS access
times before exercising link traversal. Direct traversal, relative soft-link
chains, and recursive directory creation through a link passed after path
calls gained bounded link resolution. Link removal preserves its target;
hard-linking a soft link returns `Unsupported` because AmigaDOS `MakeLink`
follows the source lock. Rename through a linked parent, and target permission
and modified-time updates through a link, pass focused regressions. Unicode
names outside Latin-1 return `InvalidInput`; Latin-1 names round-trip.
Concurrent recursive creation (10 rounds, eight workers, 10 levels) passed
after retrying the brief exclusive lock held by `CreateDir`; the measured run
took 41.61 seconds on emulated 68020, so this fallback still needs profiling.
`File::read_buf` now writes directly into uninitialized space and advances by
the DOS byte count. AmigaDOS cannot seek past EOF and moves its handle cursor
when shrinking; `File` keeps a shared deferred cursor for cloned handles,
fills gaps and extensions with zeros, and preserves the Rust cursor contract.
Upstream truncation and focused sparse-seek tests passed on FS-UAE 68020. The
Amiga directory stress case uses 1,024 entries.

Upstream `coretests` compiles and links for Amiga in debug and release profiles
with `compiler-builtins-mem`. Pointer tests now use explicit alignment where
their assertions need it; memory layout tests use the AmigaOS ABI's 2-byte
alignment for 32-bit values. Two `f128` tests needed math capability gates. A
large relocation group in the 3.7 MiB release Hunk prevented AmigaDOS from
loading it. The Hunk writer now splits relocation tables into smaller groups,
and linker smoke checks 65,536 relocations. The release Hunk lists 2,977 tests
on FS-UAE 68040.
A full run passed 2,725 tests with 0 failures in 349.49 seconds; 5 were ignored
upstream and 247 `should_panic` tests were filtered because AmigaOS currently
uses panic-abort. The M68k backend fixes address-register immediate sign
extension and narrow checked-multiplication overflow; both caused core test
failures before correction. See
[`smoke/test-upstream-fsuae.py`](smoke/test-upstream-fsuae.py).
On FS-UAE 68020, the corrected Unicode range, checked multiplication,
socket-address parsing, and all 48 pointer tests also passed. A full 68020
`coretests` run was still open for that earlier Hunk.
A full FS-UAE 68020 attempt with 64 MiB Zorro III RAM timed out after 1,200
seconds during `iter::range::test_char_range`, with no reported failures up to
that point. A later run using a stale Hunk exposed the pre-fix narrow checked
multiplication bug; the rebuilt Hunk passes that socket-address regression.
The rebuilt full run passed through `num::flt2dec::strategy::dragon` and then
hit its 3,600-second suite limit during `grisu::exact_sanity_test`, with no
reported failures. The Grisu group then passed all 8 tests in its own bounded
68020 run (966.52 seconds). The timeout covers the whole suite. Separate true
68020 runs also passed `ops` (48), `option` (32), `panic` (8), `pattern` (9),
`pin` (1), `pin_macro` (7), `process` (1), `ptr` (48), `result` (27), `simd`
(1), `str` (18), `str_lossy` (2), `task` (2), `time` (42), `tuple` (12), and
`waker` (2), all without failures. The 186-case `slice` group exceeded its
1,800-second limit during `select_nth_unstable` after earlier cases passed;
the same 68020-built Hunk passed all 186 on the faster FS-UAE 68030 profile
in 223.54 seconds. The 18-case `unicode` group exceeded its 900-second limit
during `to_casefold` after nine cases passed; the same Hunk passed all 18 on
FS-UAE 68030 in 56.73 seconds. Those earlier FS-UAE runs used real speed for
68020 and maximum speed for 68030+; subsequent 68020 runs explicitly use the
uncapped clock. These timeouts do not establish test failures or CPU-specific
code-generation gains. The same current 68020-built Hunk passed a
complete FS-UAE 68030 run: 2,725 passed, 0 failed, 5 ignored, 247
panic-abort cases filtered, in 469.00 seconds. A complete true 68020 run of
the later 3,459,492-byte Hunk is documented above.
