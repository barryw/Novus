# 68020–68060 differences and abstraction points

**Status:** design inventory, not implemented or hardware qualification. Scope
CPU behavior separately from OCS/ECS/AGA, OS version, FPU presence, and free
memory; those are independent capabilities.

## Recommended support scope

| Processor | Role | Why |
| --- | --- | --- |
| 68020 | Default executable baseline and software fallback. | Preserves one portable binary across Novus's supported classic machines. |
| 68030 | Compatibility target; tune only where measurements show a win. | Adds an on-chip data cache and MMU, but most application-facing arithmetic remains covered by the 020 baseline. External FPU is optional. |
| 68040 | Main optional acceleration target. | Integrated FPU on full 040, different cache behavior, and meaningful opportunity for tuned code. LC/EC variants cannot be assumed to have an FPU. |
| 68060 | Compatibility target; tune after correctness. | Some 020/040 instructions trap into software emulation; avoiding those traps may matter more than adding new public APIs. LC/EC variants may lack FPU. |
| Apollo 68080 | Run baseline code where qualified; defer AMMX and CPU-specific tuning. | Distinct extension and weak standard detection; current Novus profile has no Apollo hardware run. |

The 68040 manual describes FPU-less LC/EC derivatives and a hardware FPU for
basic arithmetic but software routines for transcendental operations. The
68060 manual lists unimplemented 64-bit multiply/divide, MOVEP, CAS2, CHK2,
and CMP2, handled by an optional emulation package. These CPUs are not a
monotonic instruction ladder. [68040 manual](https://www.nxp.com/docs/en/reference-manual/MC68040UM.pdf#page=246),
[68060 manual](https://www.nxp.com/docs/en/data-sheet/MC68060UM.pdf#page=366).
The [68020 manual](https://www.nxp.com/docs/en/reference-manual/M68020UM.pdf#page=49)
describes its instruction cache; the [68030 manual](https://www.nxp.com/docs/en/reference-manual/MC68030UM-P1.pdf#page=135)
describes its write-through data cache and [MMU](https://www.nxp.com/docs/en/reference-manual/MC68030UM-P2.pdf#page=187).
The [Apollo core documentation](https://wiki.apollo-computer.com/doku.php?id=apollo_core%3Astart)
describes AMMX and an implementation outside the Motorola line; Novus cannot
identify 68080 reliably from standard Exec attention flags alone.

## Difference inventory

| Area | Observed difference | Owner / abstraction point | Developer-facing result |
| --- | --- | --- | --- |
| Integer instruction legality | 060 traps on some 020/040 instructions, notably 64-bit product and 64/32 division. | Compiler instruction selection and compiler-builtins; linker/profile diagnostics for raw assembly. | Ordinary Rust integer operations keep their semantics; no CPU-specific API. |
| Integer performance | Instruction latency, pipelines, and cache sizes differ. An instruction legal on every target may be slow on one. | LLVM cost model and measured whole-function variants when worthwhile. | Ordinary Rust code; optional tuning without raising baseline ISA. |
| Floating point | 020/030 may use external 68881/68882; full 040/060 have integrated FPU, LC/EC variants may not. 040 basic arithmetic is hardware, transcendental functions use software. | Target runtime math helpers and compiler FPU codegen, selected by verified FPU capability; preserve baseline ABI. | `f32`/`f64` and `core`/`std` math remain normal Rust. No manual backend selection. |
| Cache and DMA | 020, 030, and 040 require different actions around DMA; OS cache vectors may also be patched for external caches or MMUs. | L2 owns DMA buffer transitions and calls Exec cache APIs where appropriate. L1 exposes exact NDK calls. | Copper, blitter, sprite, audio, and device buffers use safe ownership; no CPU-specific cache calls in L3. |
| Generated or modified code | Instruction caches can hold stale code after runtime patches or generated code. | L2 runtime/loader uses Exec cache-clear APIs; L1 retains raw control. | Normal static Rust code needs no special API. |
| MMU and memory mapping | 030 and full 040/060 have different MMU facilities; EC variants differ. | OS and L1/L2 system-extension APIs. | No general L3 MMU abstraction for application code. |
| Capability detection | CPU class, FPU class, chipset, and available memory are independent; Exec may underreport a CPU. | L2 capability snapshot and conservative one-time dispatch. | Unknown capability selects baseline/software path. |

AmigaOS `CachePreDMA`/`CachePostDMA` explicitly vary behavior by CPU, cache
mode, and MMU and permit patched vectors for future or external cache systems.
Use their semantics rather than hard-code a CPU-number switch inside each
subsystem. They are primarily device-driver interfaces; apply only at genuine
DMA ownership boundaries, not once per scanline or Copper instruction.
[CachePreDMA](https://developer.amigaos3.net/autodocs/exec.library/CachePreDMA.html),
[CachePostDMA](https://developer.amigaos3.net/autodocs/exec.library/CachePostDMA.html).
Exec's `CacheClearU` covers modified or generated instructions.
[CacheClearU](https://developer.amigaos3.net/autodocs/exec.library/CacheClearU.html).

## Boundaries to build

1. **Compiler/LLVM:** model legal instructions and costs per CPU. Keep 68020
   fallback correct on 060 without relying on costly exception emulation.
   Reject or warn about unguarded specialized instructions in a portable
   binary. Do not add a public wrapper for ordinary `u64` multiplication.
2. **Target runtime:** preserve the existing software-float calling convention
   and Rust arithmetic API. Add hardware helpers only after FPU register,
   ABI, rounding, and exception behavior are qualified. Probe once and select
   a small backend. For tight loops, dispatch a whole specialized function if
   per-operation calls erase the gain. Compiler-builtins and math helpers sit
   beneath the SDK layers; they do not require a new L3 math API.
3. **L2:** own DMA/cache synchronization and resource lifetimes. Use OS APIs at
   setup or ownership transitions; avoid repeated CPU checks and hidden waits
   in hot paths. Expose safe capabilities to L3; keep raw cache/MMU controls at
   L1/L2 with explicit caller obligations.
4. **L3:** keep common Rust and Amiga APIs. Developers may inspect CPU/FPU for
   deliberate tuning, but normal math, graphics, sound, and file operations
   should not require a processor choice.

Do not create one broad `CpuBackend` trait or duplicate `std` for each CPU.
Add a backend only for a measurable operation whose semantics match across
implementations. [Custom-chip differences](chipset-differences.md) have their
own OCS/ECS/AGA matrix; CPU number cannot stand in for chipset capability.

## Current Novus gaps and qualification

`-C target-cpu=M68020` through `M68080` is accepted, but most 020/030/040/080
builds tested so far are byte-identical; this does not prove tuning. M68040
scalar float still lowers to software helpers. Current M68060 64-bit product
uses a libcall, avoiding its unimplemented instruction. Exec CPU/FPU queries
exist, but no automatic specialized backend does. See
[CPU profile evidence](../toolchain/CPU_PROFILES.md).

Qualify 020/030/040/060 instruction legality, FPU-present and FPU-absent
variants, arithmetic semantics, DMA/cache boundaries, code size, and execution
time. FS-UAE checks precede real hardware runs. Current Miggy1200 evidence
covers 020 hardware; 030/040/060 hardware and 68080/AMMX need separate access
and tests before claiming native support or speedups.
