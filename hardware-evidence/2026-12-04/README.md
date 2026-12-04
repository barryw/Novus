# FPU addition helper, 2026-12-04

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
