# M68k CPU profiles

Target ABI: `m68020-unknown-amigaos`. Select CPU with Clang `-mcpu=68020`,
`68030`, `68040`, `68060`, or `68080`; with Rust use `-C target-cpu=M68020`
through `M68080`. Keep one ABI and one SDK across profiles.

| CPU | LLVM/Clang and Rust acceptance | Generated code validation | CPU tuning |
| --- | --- | --- | --- |
| 68020 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` passes FS-UAE and Miggy1200 | Baseline only |
| 68030 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` passes FS-UAE 68030 | No 68030 scheduling model or native run |
| 68040 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` passes FS-UAE 68040 | No 68040 scheduling model or native run |
| 68060 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` passes FS-UAE 68060 | No 68060 scheduling model or native run |
| Apollo 68080 | Mac arm64 and Linux x86_64 | C/assembly and Rust Hunks link on both; full Rust `stdcheck` binary passes FS-UAE 68060 compatibility run | 68060-compatible lowering only; no AMMX, Apollo scheduling, or native run |

All five profiles currently use `GenericM68kModel`. In the small
`cpu-profile.c` fixture, 68020 and 68080 output is identical. CPU acceptance
does **not** establish optimal code or instruction legality for every program.
An earlier full `stdcheck` Hunk was byte-identical across all five Rust CPU selections
(359,460 bytes; SHA-256 `6070f06a8ad307a01cd32c3fd8d48ab570d5e51887481fac49ccc00c673274a7`).
Verbose Cargo output confirms `-C target-cpu=M68040` reaches `rustc`; the
identical binaries are not evidence of CPU-specific optimization. The FS-UAE
harness loads checked-in profiles from [`smoke/fsuae-profiles`](smoke/fsuae-profiles)
through `NOVUS_CPU=68020|68030|68040|68060`. It adds the disposable drive,
Kickstart path, and mode-specific settings at runtime. Each current `stdcheck`
Hunk passed the matching profile. FS-UAE has no 68080 CPU profile, so the
68080-selected Hunk ran under the 68060 profile as a compatibility check.

The socket-error `stdcheck` was rebuilt in
separate target directories with `-C target-cpu=M68020` through `M68080`.
All five 631,616-byte Hunks are byte-identical (SHA-256
`0794e8b306a146cd132335e560abc6113e8e1c2f2d513d6559964baa69721312`).
Full eight-group `stdcheck` passes FS-UAE on matching 68020, 68030, 68040,
and 68060 CPUs; the 68080-selected Hunk passes on FS-UAE 68060 compatibility
mode. Focused network checks, including TCP peek, vectored I/O with an empty
first buffer, connected UDP send/receive, and `BrokenPipe` after shutdown,
also pass all four profiles and 68080 compatibility. Miggy1200 passed focused
network and full default checks on the same Hunk. CPU-specific tuning and
real 68030/68040/68060/68080 hardware remain unqualified.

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
Explicit Clang `-mhard-float`/`-m68881` now fail: current M68k backend still
lowers double addition to `__adddf3` even with those flags, so advertising
hardware FP would be false. Rust's raw FPU target features need the same
codegen audit before they become supported profile options. Do not infer that
68040/68060/Apollo FPU support is optimized from CPU selection alone.

Acceptance gates before calling any profile tuned or certified:

1. Check instruction legality and ABI through differential C/Rust/assembly
   fixtures, including floating point, atomics, alignment, calls, and returns.
2. Add CPU-specific instruction selection and scheduling where measured wins
   justify them; compare size and cycles against equivalent C.
3. Execute generated programs on each real CPU. Run Apollo AMMX tests on
   Apollo hardware. Track crashes and diagnostics as release failures.

Run current host smoke matrix with `smoke/test-cpu-profiles.py` and
`smoke/test-rust-link.py --cpu=M680XX` using host `dist/<host>` binaries.
