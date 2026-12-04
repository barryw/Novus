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
