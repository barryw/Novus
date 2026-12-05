# Miggy1200 qualification, 2026-12-04

## Memory primitives regression

Fresh M68020 `stdcheck` Hunk: 1,007,220 bytes, SHA-256
`51c002ad3da1f29b890bd22ac10e9e03f3e8fc54e77ec74206055ec61e8fce6b`.
The test calls `memcpy`, `memmove`, and `memset` directly across lengths 0–80
and offsets 0–15, checking each byte against an independent oracle. The ISO
upload and readback matched SHA-256
`f633f16a7e401cc2d77e5d5b4d3d6298467ecc428806bc9de6cf2bc89221538e`.
[`CD0:stdcheck one "two words"`](memory-primitives-stdcheck.png) passed all
eight runtime groups and returned to Shell without Guru. CD0 was ejected,
temporary ISO deleted, and board settings matched the pretest snapshot.

Fresh M68020/30/40/60 selected Hunks passed the memory check and complete
eight-group suite on matching FS-UAE profiles. M68030 was byte-identical to
M68020; M68040 Hunk SHA-256 was
`141ea3309f9d23b93b0be658f745d613f8687770ac1fca87a535bd569139c842`;
M68060 was
`35088b4b9a14c99d8f2c876cc2c1359f4b1f04132f9ec88cf287562ef9752a03`.
M68080 linked byte-identically to M68040 but has no Apollo hardware run.
Disassembly confirms `MOVE16` in M68040/60/80 `memcpy` and its absence from
M68020. FS-UAE's 68060 profile reports M68040 to the guest, so that run is
an emulator compatibility check, not native 68060 qualification. Speed remains
unmeasured.

## FPU addition helper

Fresh M68020 `stdcheck` Hunk: 992,468 bytes, SHA-256
`9c94c8e3ba49edda4428b8f2a16e67fcd861409be4179ff64a202c4726fccbee`.
The Rock Ridge/Joliet ISO uploaded to Miggy1200 and read back with matching
SHA-256 `769245d6b3fd0de4eaecac20a2019bc387522ce27a2f6bf499e9b3cf16365e22`.
[`CD0:stdcheck one "two words"`](fpu-add-stdcheck.png) reported
`PASS 8 runtime checks` and returned to Shell without Guru. Its 4,292
`f32` additions compared hardware-selected result bits with the original
software helper. Miggy1200 has no FPU, so this run qualified software fallback.
CD0 was ejected, temporary ISO deleted, and board settings matched the
pretest RPC snapshot.

Fresh M68020, M68030, M68040, and M68060 selected Hunks passed all eight
runtime groups on matching FS-UAE profiles. Their SHA-256 values were,
respectively, `9c94c8e3ba49edda4428b8f2a16e67fcd861409be4179ff64a202c4726fccbee`,
`b4c811cfd3e01ce07b6558f01ff0385f9895f8b94b1397dc4aeaa7c53ca44b5a`,
`44286babfb63078f037dcf32f6934bed638d29c325fdc4cbbbb1a358f6983d02`,
and `e53a897ac33a71a66cb52ae0ace39e42eddf3162582933df586c6355bc386432`.
Exec reported an integrated FPU for FS-UAE 68040; FS-UAE 68060 reported no FPU.
A separate `cli-stub` without floating-point use built and ran on FS-UAE 68020;
its linked ELF contains neither `__addsf3` nor `__novus_addsf3_soft`.

68060, 68881/68882, and Apollo FPU paths remain untested on hardware.

## FPU multiplication helper

Fresh M68020 `stdcheck` Hunk with `__mulsf3`: 992,868 bytes, SHA-256
`e458ae0a1b78548ac5f08f4c8a2be27fe5854fb75d7d17854fd8f817044864f3`.
The ISO upload and readback matched SHA-256
`583bcb4fee144e2e0a8ab13096268949dc490163c3bb6d7c25421c82844909d0`.
[`CD0:stdcheck one "two words"`](fpu-mul-stdcheck.png) passed all eight
runtime groups and returned to Shell without Guru. The suite compared 4,292
operand pairs each for `f32` addition and multiplication against software
results. Miggy1200 has no FPU, so this checked the runtime fallback. CD0 was
ejected, the temporary ISO deleted, and board settings matched the pretest
RPC snapshot.

Fresh M68020, M68030, M68040, and M68060 selected Hunks passed all eight
runtime groups on their matching FS-UAE profiles. Their SHA-256 values were
`e458ae0a1b78548ac5f08f4c8a2be27fe5854fb75d7d17854fd8f817044864f3`,
`e458ae0a1b78548ac5f08f4c8a2be27fe5854fb75d7d17854fd8f817044864f3`,
`6e6639b3668e4c9cd3241493ffc48915fd9d6d7163db014f0d97dea1b78b9821`,
and `5f5fed5866c3662bf23404e1ffa810de5fa7fd838865427f9ef2b48b5400a6a6`.
FS-UAE 68040 reported an integrated FPU; FS-UAE 68060 reported none. A fresh
`cli-stub` with no floating-point use built and ran on FS-UAE 68020; linked
ELF contains neither `__addsf3` nor `__mulsf3` nor their software aliases.

## One linked FPU helper per operation

Fresh M68020 `stdcheck` Hunk: 993,116 bytes, SHA-256
`b0d1ca5627afe302fdf0f134d775a522b85b83bb6ebd30967cfbb78f48c4f108`.
Fresh upstream `coretests` Hunk: 3,459,932 bytes, SHA-256
`c4463a189b37c2c0ef1917304fbb0125120d9e944236fcd30843af13baa641c5`.
The two-Hunk ISO upload/readback matched SHA-256
`7f2ff737327bc54336e36cae3d9cb80f043b0d8fd5de94df7fa8286fc16b9f71`.

[`CD0:stdcheck one "two words"`](fpu-symbol-stdcheck.png) passed all eight
runtime groups, including 4,292 operand pairs each for `f32` addition,
subtraction, and multiplication. Then
[`CD0:coretests --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic num::floats`](fpu-symbol-coretests.png)
passed 378, failed 0, ignored 0, filtered 2,599. Both returned to Shell
without Guru. The same rebuilt `coretests` Hunk passed 378 on FS-UAE 68020
and 68040. Miggy1200 has no FPU, so its runs verify software fallback and
that new linker symbols resolve; FS-UAE 68040 exercises installed FPU path.
The ISO was ejected and deleted, and board settings matched the pretest RPC
snapshot. `cli-stub` also built and ran on FS-UAE 68020 with this toolchain.

## Final AmigaOS-only symbol selection

The compiler-builtins change is scoped to AmigaOS m68k; other m68k targets
retain their software `__addsf3` and `__mulsf3` definitions. A fresh M68020
`stdcheck` Hunk built from that final source is 993,252 bytes, SHA-256
`19de5e4e36d2d4aa6bc1191ce4b06d45ba085cdb41d8c94a6f870bd64bb84bcc`.
Its ISO upload/readback matched SHA-256
`6af5f283488cf8f2d1092a70171d51e87ef1557a6fe3a77ea0081840d42a2ff8`.
[`CD0:stdcheck one "two words"`](fpu-symbol-final-stdcheck.png) passed all
eight runtime groups and returned to Shell without Guru. The ISO was ejected,
deleted, and board settings matched the pretest snapshot. Rebuilt upstream
`coretests` remained byte-identical to the Hunk qualified above (SHA-256
`c4463a189b37c2c0ef1917304fbb0125120d9e944236fcd30843af13baa641c5`).

Fresh M68020, M68030, M68040, and M68060 selected `stdcheck` Hunks pass all
eight runtime groups on matching FS-UAE profiles. Their SHA-256 values are
`19de5e4e36d2d4aa6bc1191ce4b06d45ba085cdb41d8c94a6f870bd64bb84bcc`,
`19de5e4e36d2d4aa6bc1191ce4b06d45ba085cdb41d8c94a6f870bd64bb84bcc`,
`7af89b497cf03fcf67d11c51a2a208c3dc225e3fecc15d08fb9ac90b98e9c602`,
and `84a4b0307bc8e1da736a29dd25d0bf9662670c246b07bdfca60ab66bdbb7df9a`.

## Single-precision division and rounding

The AmigaOS `__divsf3` now dispatches through the same FPU assembly helper
as addition and multiplication. All three operations set FPCR to nearest,
single-precision rounding, then restore caller FPCR and FPSR. Special operands
and non-normal results take the software path. The [Motorola instruction
reference](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf#page=338)
states that `FDIV` uses FPCR rounding precision.

Fresh M68020 `stdcheck` Hunk: 993,692 bytes, SHA-256
`9e1d08043f4fc650a9aef9927225dbc6c2ce7d5a17e3a685f4a2d1dff637e2a3`.
It compares 6,340 operand pairs each for add/sub/mul/div against software
result bits. The full eight-group suite passed with this same Hunk on FS-UAE
68020/30/40/60; FS-UAE 68040 reports an integrated FPU.
[`CD0:stdcheck one "two words"`](fpu-div-stdcheck.png)
passed the same suite on Miggy1200 and returned to Shell without Guru.
Miggy1200 has no FPU, so it qualifies the software fallback and linker
symbols. Local and staged Hunk hashes matched; ISO upload/readback matched
SHA-256 `a11f1473f278d2e40a613c28119812d46502a6a2c86603f10f5243c912052a2d`.
The ISO was ejected and deleted, and board settings matched the pretest
snapshot. Physical 68881/68882, 68060 FPU, and Apollo runs remain open.

## Double-precision FPU helpers

The forked LLVM assembler now encodes and disassembles `FMOVE.D` between
memory and FPU registers on 68881/68882 or 68040 targets. The `f64`
software-ABI helpers dispatch add, multiply, and divide through FPU assembly
when Exec reports one; subtraction calls the shared add helper with its
second sign bit flipped. The helpers use FPCR `0x80` for nearest,
double-precision rounding and restore FPCR/FPSR. [Motorola's FPCR
table](https://www.nxp.com/docs/en/reference-manual/MC68040UM.pdf#page=247)
defines that precision setting.

Fresh M68020 `stdcheck` Hunk: 996,164 bytes, SHA-256
`39b734531c6cddd683ddfd5c574ca36f76ded38894e65b903851318d32b39a3c`.
It compares 3,241 operand pairs each for `f64` add/sub/mul/div bitwise
against the original software helpers, alongside the 6,340-pair `f32`
checks. The full eight-group suite passed with this same Hunk on FS-UAE
68020/30/40/60; FS-UAE 68040 reports an integrated FPU.
[`CD0:stdcheck one "two words"`](fpu-f64-stdcheck.png) passed all eight groups
on Miggy1200 and returned to Shell without Guru. Its software fallback ran
because Miggy1200 has no FPU. The staged Hunk hash matched the local build;
ISO upload/readback matched SHA-256
`b05953ad4782307789444986ececf50b139e97733b5edc7d3938b15b037687bf`.
The ISO was ejected and deleted, and board settings matched the pretest
snapshot. A fresh 43,568-byte `cli-stub` with no floating-point use linked
without any f32/f64 helper symbols and passed FS-UAE 68020.

Physical 68881/68882, 68060 FPU, Apollo, and throughput remain untested.
LLVM was built with `LLVM_INCLUDE_TESTS=OFF`, so the new MC test was run with
`llvm-mc`/`FileCheck` for 68040 and 68020+68881 and with
`llvm-objdump`/`FileCheck` for decoding; full LLVM lit suite was not run.

Fresh upstream `coretests` Hunk: 3,460,500 bytes, SHA-256
`d17af7ee9e688b016dc3e0ebc92827c2a7e2be89322b47305e21e92a68fb7dfd`.
The focused `num::floats` group passed 378/378 on FS-UAE 68020 and 68040,
with 2,599 outside that group filtered. It also passed 378/378 on
[`Miggy1200`](fpu-f64-coretests.png), returned to Shell without Guru, and
reported zero failures. ISO upload/readback matched SHA-256
`754505a0681a04f40f63f094ae9dd52b6e6c27860ed0544477beb30ed7716076`.
The ISO was ejected and deleted; board settings matched the pretest snapshot.

## Square root FPU dispatch

`sqrtf` and `sqrt` now use `FSQRT.X` for positive normal inputs when Exec
reports an FPU. They set FPCR to nearest single or double precision, restore
FPCR/FPSR, and use the original libm implementation for negative, zero,
subnormal, infinity, and NaN inputs. [Motorola's instruction
reference](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf#page=142)
specifies `FSQRT` and its rounding modes.

Fresh M68020 `stdcheck` Hunk: 996,852 bytes, SHA-256
`0e52cb9bc294d46e52b480dfdfa381ba8599a36f2d1b6a694098003d19946dc0`.
It compares 6,340 `f32` and 3,241 `f64` square-root calls bitwise against
the software implementation, alongside the existing arithmetic comparisons.
The full eight-group suite passed with this same Hunk on FS-UAE
68020/30/40/60. FS-UAE 68040 exercised the FPU path; other listed profiles
used the software path.
[`CD0:stdcheck one "two words"`](fpu-sqrt-stdcheck.png) passed all eight groups
on Miggy1200 and returned to Shell without Guru. The staged Hunk hash matched
the local build. ISO upload/readback matched SHA-256
`58f78ff4e1f5720084b1c0186443d4643a703438df82516ba36ba299e4300fbf`.
The ISO was ejected and deleted, and board settings matched the pretest
snapshot. LLVM MC encoding tests passed `llvm-mc`/`FileCheck` for M68040 and
M68020+68881; full LLVM lit was unavailable in the current tests-off build.
Physical 68881/68882, 68060 FPU, Apollo, and speed remain unverified.
Fresh 43,568-byte `cli-stub` linked without either square-root helper and
passed FS-UAE 68020, so unused helpers do not enter no-float binaries.

After restoring the original Apple compiler-builtins symbol gate, the Rust
distribution produced a second 996,852-byte Hunk, SHA-256
`cea8f0cc5d419a131928c5475b943ca215de61676a0eb9a9c89845e431363dd1`.
This final-source Hunk passed the full eight-group suite on FS-UAE
68020/30/40/60 and [`Miggy1200`](fpu-sqrt-final-stdcheck.png), with no Guru.
The remote staged Hunk matched the local SHA-256, and ISO upload/readback
matched SHA-256
`9d49fdd24c77ab0c3a3fc561a2dfbb0f0fa70a566d8f0587741e8924ab36a11d`.
CD0 was ejected, temporary ISO deleted, and board settings restored.

Fresh upstream `coretests` built from the final square-root source linked as a
3,460,692-byte M68020 Hunk, SHA-256
`fdd1def16c6765c3d566670cf30ccea91189eec0840e925a602131d8ce47e529`.
The `num::floats` group passed 378/378 on FS-UAE 68020 (13.87 seconds) and
68040 (0.40 seconds), with 2,599 other cases filtered. The same Hunk passed
378/378 on [`Miggy1200`](fpu-sqrt-coretests.png), with no failures or Guru.
Its remote staged SHA matched the local Hunk; ISO upload/readback matched
SHA-256 `5c6f9f6230392e88a0b8564fcb08957e472a40cdb56cdfae71124104988d80a1`.
The ISO was ejected and deleted, and board settings matched the pretest
snapshot. This focused group does not certify the 2,599 filtered cases.

After guarding DOS Process operations in bare Exec tasks, a fresh 1,000,572-byte
M68020 `stdcheck` Hunk (SHA-256
`61a159009d8795df5131a1bd9fae9e1d5870772c09c54cd73a5fb11654a343e0`)
passed its full eight-group suite on FS-UAE 68020 and
[`Miggy1200`](bare-task-stdcheck.png). The bare-task check also passed FS-UAE
68040. It exercises cached startup arguments, process environment reads,
directory and process-launch errors, wall-clock time, sleep, and timed wait.
The staged Hunk SHA matched the local build, and ISO upload/readback matched
SHA-256 `458c31abe117386c84e712bba9b73b4b451ff1427e8764c4edda4cc4e6784d1e`.
Miggy1200 returned to Shell without Guru; ISO was ejected and deleted, and
board settings matched the pretest snapshot.

After guarding new path-based `std::fs` operations and standard I/O on bare
Exec tasks, a fresh 1,003,348-byte M68020 `stdcheck` Hunk (SHA-256
`c7a655784fe13dee785999253f3ba728c73a7ceadd93dd19162fedccab9985c6`)
passed its full eight-group suite on FS-UAE 68020 and
[`Miggy1200`](bare-task-fs-stdio-stdcheck.png). Its bare-task check verifies
`Unsupported` for metadata, file open, directory read, stdin, stdout, and
stderr, plus false terminal detection. The staged Hunk SHA matched the local
build; ISO upload/readback matched SHA-256
`f94a55fbfe1a103b6fdd641b1480f432073bfa895b0e131dd317d48d9071d713`.
The board returned to Shell without Guru. ISO was ejected and deleted; board
settings matched the pretest snapshot.

After making `std::thread::Builder::spawn` work from bare Exec tasks,
a fresh 1,005,172-byte M68020 `stdcheck` Hunk (SHA-256
`830fb0cd8741d860c393077ec2ea03b74ee7fdb4c1ec7fc17194f45f19f8028a`)
passed its full eight-group suite on FS-UAE 68020 and
[`Miggy1200`](bare-task-spawn-stdcheck.png). The bare task spawned and joined
a DOS-process Rust worker; that worker resolved `current_exe` and read `RAM:`.
Focused bare-task checks also passed FS-UAE 68040. The staged Hunk SHA
matched the local build; ISO upload/readback matched SHA-256
`7c1c15511cf8e20fa8db0aa3d622e8e24c0345d9729dad0406ddb3f91a63e246`.
Miggy1200 returned to Shell without Guru. ISO was ejected and deleted, and
board settings matched the pretest snapshot.

A current-source 2,969,852-byte upstream `alloctests` integration Hunk
(SHA-256 `8b2ef9df0ce0fa7fad2308ba90707d4ced987dafe4cee3eaffc8edaf8132fd55`)
passed its `io::` group on FS-UAE 68020 and
[`Miggy1200`](upstream-alloc-io.png): 127 passed, 2 panic-dependent tests
ignored, zero failed. The group covers buffered I/O, cursors, copy
specializations, read limits, and error paths. The staged Hunk SHA matched the
local build; ISO upload/readback matched SHA-256
`85fd571ab28e748718ea698e5d7f8a50db2e8fb96d888f1c12a70d7d77644e07`.
Miggy1200 returned to Shell without Guru. ISO was ejected and deleted, and
board settings matched the pretest snapshot.

## Filesystem and process best-effort contracts

Fresh M68020 `stdcheck` Hunk: 1,025,236 bytes, SHA-256
`af1fe52b09b65778d66b0d89c94ac56bb6ba7156fe3a7b94af6196cbfedd0f7b`. It adds
exclusive `create_new`, append writes, `rename` replacement of a closed file,
handler-flush `sync_all`/`sync_data`, per-child `env_remove`/`env_clear`, and
`Child::kill` as a Ctrl-C request.

`NovusStdFsProc-20261204.iso` (1,396,736 bytes) upload and full readback
matched SHA-256
`2a4cfa658d4ae2d94b73319ba111a47952ec3fd27919544e66c8604ceb858db7`. From
Miggy1200 Shell with `RAM:` as current directory:

- [`CD0:stdcheck one "two words"`](fs-process-stdcheck.png) passed all eight
  runtime groups.
- [`--novus-command-check`, `--novus-spawn-check`, and
  `--novus-output-check`](fs-process-command-spawn-output.png) printed
  `PASS command`, `PASS spawn`, and `PASS command output`.

Every command returned to Shell without Guru. The same Hunk passed FS-UAE
68020 default, command, spawn, output, path-search, and resident modes. ISO
was ejected and deleted, and board settings matched the pretest snapshot.

Not run on Miggy1200: path-search and resident modes (need fixture setup on
the system volume), upstream `std` unit groups for this build, and other CPU
profiles. File checks ran against `RAM:` only, not the FFS system volume.

## Panic unwinding and Ctrl-C exit

Two M68020 `stdcheck` Hunks from the same source:

- `panic = "abort"` (workspace profile): 1,030,236 bytes, SHA-256
  `04f84765882d908df4f978b262937b948d417a004f9b7c1bafe42c00ba0482a3`.
- `panic = "unwind"` (`-Cpanic=unwind`): 1,265,592 bytes, SHA-256
  `31899a8d00b87c20f2b762a03b7f4bd4489ac97904c9addaba057ad050651ab6`.

`NovusUnwind5-20261204.iso` (2,672,640 bytes) upload and full readback
matched SHA-256
`e2cee01ac7b78203c787531ec4dfe0ba63b8d816b55307181172b52871a16422`. On
Miggy1200 the unwind Hunk printed [`PASS unwind`](unwind-check.png), then
[`PASS backtrace`, `PASS spawn`, and `PASS command`](unwind-backtrace-spawn-command.png),
and passed [all eight runtime groups](unwind-stdcheck.png). The unwind check
catches static, formatted, and out-of-bounds panics, runs 41 destructors
across 41 frames, unwinds through a frame with over-aligned locals, resumes a
caught panic into an outer catch, and receives a worker panic through
`JoinHandle::join` with its mutex poisoned.

The abort Hunk printed
[`PASS backtrace`, `PASS spawn`, and `PASS command`](unwind-abort-backtrace-spawn-command.png)
and passed [all eight runtime groups](unwind-abort-stdcheck.png) from the same
ISO.

The spawn check covers the Ctrl-C contract: `Child::kill` ends a sleeping
child and a child blocked in `join` with code 5, and a child that called
`set_break_exit(false)` exits with its own code. Each spawn screenshot shows
the two `***Break` lines those children print.

Every command returned to Shell without Guru. The ISO was ejected and deleted,
and board settings matched the pretest snapshot. Both Hunks passed FS-UAE
68020 default, command, spawn, output, path-search, resident, and backtrace
modes; the unwind Hunk also passed `--mode=unwind` there.

## Final toolchain, 2026-12-05

Rerun after the last compiler, LLVM, and `std` changes, including the LLVM
tail-call and return-address fixes. Miggy1200 has a 68020 without FPU. Hunks
came from CD.

`novuscertc.iso` (6,533,120 bytes, SHA-256
`5b1389b389b58ba2e2459472690a165f304e34f87ace5b0c3302358f78c941e3`), three
`stdcheck` builds, each run under its own name:

| Build | Bytes | SHA-256 | Result |
|---|---:|---|---|
| `panic = "abort"` | 1,091,628 | `4383476528cd98b567f699868120e644e22a36b274f5fb81837a9dcd3590eabe` | [eight runtime groups](final-abort-stdcheck.png), [`core`](final-abort-core.png), [`backtrace` with symbol names](final-abort-backtrace.png), [`thread-stress`, 40 rounds](final-thread-stress.png) |
| `panic = "unwind"` | 1,334,824 | `7bc18cb6965db5b2ed8d265a4bf6cd605fc5e3d87857863966583fa369b52768` | [eight runtime groups](final-unwind-stdcheck.png), [`unwind`](final-unwind-check.png), [`backtrace`](final-unwind-backtrace.png) |
| `inline-fpu` | 1,090,236 | `7dd52959ce0ad6d9f3c67f8cc4b020ab09af0353a3d26e12f09b69c4458a6eb3` | [refuses to start without an FPU](final-inline-fpu-refused.png), as designed |

`novuscertd.iso` (12,490,752 bytes, SHA-256
`02146d4e2a81879a92d1ee0197e427239e4cf2b615cd5ee51bc1a6f52db12da9`), four
upstream test Hunks. The rebuilt compiler produced them byte-identical to the
previous build:

| Hunk | Bytes | SHA-256 | Result |
|---|---:|---|---|
| `std` unit, one process per test | 2,455,448 | `65a0da7e5fc7cc8956c2920261cfb25bde0414f561d6905a50be2df4521644ae` | [381 tests run, no `FAIL` line](final-std-unit.png) |
| `alloc` unit | 2,138,952 | `4b413ef9d2d0df9dc8e8a3b5cfd648f857c9b36c28ad7eb27e94bc831aa88a80` | [338 passed, 0 failed](final-allocunit.png) |
| `alloctests` | 3,621,016 | `d72bad04a3b256a41037785ab58d093f606d920125aadf8bb77e3cbf235b8feb` | [1,503 passed, 0 failed](final-alloctests.png) |
| `coretests` | 3,841,984 | `0e798f8f301909d31a9e8b287ae4be9ac6e03c035bfce2913e80d1a5ac637b4c` | [2,997 passed, 0 failed, 2 ignored](final-coretests.png) |

Random doctests. The `std::random` and `core::random` doc examples fail on
FS-UAE only because it has no `novusrng.library`. On the board, which has the
entropy provider, the three `std::random` example Hunks
(`novusrng1.iso`, 1,148,928 bytes, SHA-256
`3b4e9452c7ab66672325a092c6a2e82518f86881df4b836c77da5c3ee5d3a6ce`) each
[return code 0](final-random-doctests.png), and so does the
`RangeInclusive::sample` example Hunk shared by the twelve `core::random`
doctests (`novusrng2.iso`, 624,640 bytes, SHA-256
`cfe6725f9313de2e08ad154eb45b4b72fc6757e05dc5d8c32b0d17d5f59d8093`,
[screenshot](final-core-random-doctest.png)).

Every command returned to Shell without Guru. After each ISO the runner
ejected and deleted it, and board settings matched the pretest snapshot.

Not run on the board: SIMD tests, the other doctests, the `std::sync` and smaller
integration Hunks, and `inline-fpu` code on a real FPU (the board has none).
