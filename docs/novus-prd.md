# Novus — Product Requirements Document

**Product:** Novus, a Rust toolchain for 68k AmigaOS
**Repository:** [barryw/Novus](https://github.com/barryw/Novus)
**Status:** Product requirements and implementation roadmap
**Audience:** Implementation agents, maintainers, and contributors
**Tagline:** Modern development for classic Amiga.
**Design principle:** Abstract the complexity, not the capability.

## 1. Product vision

Novus is a complete, independently maintained, cross-platform development system for classic 68k AmigaOS. It brings contemporary Rust development practices to the Amiga without replacing or hiding the capabilities of the original operating system.

Novus is not merely a compiler port. It encompasses the compiler, assembler, linker, runtime, native SDK, project templates, C/assembly interoperability, testing, debugging, asset tools, installation and packaging. A developer familiar with Rust but unfamiliar with AmigaOS should be able to install Novus, create a project, build, run, debug and distribute native software without learning the historical boilerplate of Amiga programming.

Experienced Amiga developers must retain full access to the raw NDK and native hardware/OS interfaces. High-level APIs are an option, not a restriction. Rust, C and assembly components must be able to coexist in one project and interoperate with the existing Amiga ecosystem.

### Goals

- Make ordinary Amiga application and system-extension development possible entirely in safe Rust.
- Preserve the elegant native AmigaOS architecture: Exec tasks, signals, message ports, devices, DOS handlers, Intuition, BOOPSI, ReAction, Commodities, Datatypes and ARexx.
- Eliminate manual resource management, register-call boilerplate, startup scaffolding and repetitive OS-specific code wherever sound abstractions are possible.
- Ship a self-contained, permissively licensed toolchain for macOS, Linux and Windows, with no required VBCC/vasm/vlink installation or mandatory commercial tooling.
- Produce native Hunk executables and system components that run on classic 68020+ Amigas, including real and FPGA hardware and emulators.
- Make development, testing, packaging and deployment as straightforward as modern Cargo workflows.
- Maintain independent Rust and LLVM forks without depending on upstream acceptance of Amiga-specific patches.

### Non-goals

- Designing a new Rust-like language or changing Rust language semantics.
- Reimplementing AmigaOS, requiring an alternative OS, or adding a heavyweight compatibility runtime.
- Guaranteeing system-wide memory safety on an OS with a shared, unprotected address space.
- Requiring that all Rust crates, modern C++ runtimes or all legacy assembler dialects work immediately.
- Building a full general-purpose IDE before the native toolchain and SDK are mature.
- Requiring upstream Rust or LLVM acceptance, or abandoning raw NDK access.

## 2. Users and target platforms

| Persona | Expected experience |
|---|---|
| Contemporary Rust developer | Familiar Cargo, safe APIs, templates, examples, emulator integration; no prior NDK knowledge required. |
| Existing Amiga C/ASM developer | Faithful NDK access, explicit unsafe escape hatches, easy incremental adoption and native ABI interoperability. |
| System-extension author | Implement behavior in Rust; generate resident structures, dispatch tables, startup and shutdown plumbing. |
| SDK/toolchain contributor | Documented architecture, reproducible builds, clear ABI contracts, automated regression tests. |

**Target:** classic big-endian 32-bit m68k, baseline 68020; support later compatible CPUs where practical. AmigaOS 3.2R4 is the initial reference environment, including FS-UAE and real/FPGA hardware. Preserve the existing V37 baseline where supported; each subsystem must state its actual minimum OS/library version (e.g. ReAction may require newer components). Do not imply universal 2.x compatibility until tested. 68000/68010, PowerPC and other Amiga-like OSes are outside the initial scope.

**Hosts:** native macOS (ARM64 and x86-64), Linux (x86-64 and ARM64), Windows (x86-64); Windows ARM64 may follow. These host architectures are proposed release targets, not claims of current support. No WSL, Docker, external compiler, package manager or source build should be mandatory for end users of supported binary releases.

## 3. Current implementation

- `toolchain/rust` contains the Rust fork, LLVM source, `m68020-unknown-amigaos` target, and AmigaOS `std` port.
- `toolchain/amiga-link` contains the Rust Hunk linker driver and startup code.
- `toolchain/crates` contains `amiga-sys`, `amiga-core`, `amiga`, subsystem crates, starters, and native probes.
- `toolchain/tools/ndkgen` generates low-level bindings from a local NDK. Redistribution policy and a ready-to-use binding package remain open.
- `amiga` currently contains unsafe internals. Move those into L1/L2 and enforce `#![forbid(unsafe_code)]` in L3.
- Rust and LLVM host components build separately. A single installed Novus command and self-contained distribution remain open.
- [Implementation status](../toolchain/PRD_COVERAGE.md), [stdlib audit](../toolchain/STDLIB_PORT_AUDIT.md), and [CPU status](../toolchain/CPU_PROFILES.md) record measured coverage and gaps.

These are historical observations, not a fresh build audit. **First implementation task:** inspect current branch state, `PROJECT_TYPES.md`, workspace and build scripts, generated bindings, tests, toolchain patch set, and local contributor instructions. Update the baseline against current source before modifying it. Do not assume all features listed above are complete or tested on all targets.

## 4. Mandatory three-layer SDK architecture

```text
Application / extension authored by user
                  |
        Layer 3: amiga facade
                  |
        Layer 2: amiga-exec + subsystem crates
                  |
        Layer 1: amiga-sys (raw NDK)
                  |
        Native AmigaOS / hardware
```

The layers are logical boundaries, not a requirement to create exactly three crates. Pure-format and host tooling crates may exist outside this dependency graph.
The [Amiga-specific SDK crate map](amiga-sdk-crate-map.md) proposes concrete
L2 homes and L3 modules for the required subsystems; it is design scope, not
implementation evidence.
The [Exec foundation API proposal](exec-api-design.md) gives ports, signals,
tasks, memory, libraries, and devices one canonical L2 owner. Existing
`amiga-core` remains a compatibility path during migration.

### L1 — Raw bindings (`amiga-sys`)

- Faithful NDK names, constants, layouts, LVOs, base pointers, register conventions, library and device calls.
- Preserve the NDK's C-level capabilities and native behavior through raw Rust bindings, including tag lists, callbacks and calling conventions. Rust syntax may differ, but using L1 must not require an L2/L3 wrapper or hide an NDK operation.
- Preserve explicit `unsafe` boundaries for native calls with caller obligations. No high-level ownership or application policy.
- Deterministic generation from supported NDK inputs; fail clearly on unsupported or conflicting definitions rather than guessing.
- Verify target ABI sizes, alignment, offsets, BPTR/BSTR conventions, callback ABI and register preservation against C/assembly fixtures.
- Keep a documented raw access path even as safe coverage grows.

### L2 — Resource and subsystem abstractions (`amiga-exec`, `amiga-reaction`, `amiga-commodities`, etc.)

- Canonical library, Exec, task-affinity, message port, signal, I/O request, device, memory and handle ownership abstractions.
- Safe operations enforce lifetimes, ownership, state transitions, parent/child relationships and OS version requirements. Raw escape hatches remain explicitly unsafe where needed.
- Centralize lifecycle and cleanup mechanisms; avoid independently implemented library guards and wait/reply loops.
- Keep subsystem-specific abstractions in modular crates. Do not turn `amiga-exec` into a home for unrelated OS services.
- Support borrowed native handles and explicit adoption/ownership transfer, with documented invariants. Raw pointer exposure does not grant permission to use or free it.
- Preserve `no_std`/compact use where practical; use allocation only when justified. Avoid forcing the standard runtime into every extension.

### L3 — Idiomatic application/extension API (`amiga`)

- Facade and prelude expose high-level, typed Rust builders, events, traits, errors and domain operations.
- Standard workflows must require no raw NDK constants, pointers, register manipulation, manual replies or unsafe blocks.
- Enforce `#![forbid(unsafe_code)]` in L3 crate source. Move every FFI call, pointer operation, and runtime/ABI bridge needing unsafe into L1 or L2.
- Expose raw NDK access through L1 directly rather than routing unsafe APIs through L3.
- Allow mixing layers in a single application deliberately. Raw APIs must never silently invalidate safe handles; caller responsibilities must be explicit.

### Safety and performance contract

1. L3 crate and default application/extension examples/templates use `#![forbid(unsafe_code)]`, including compatible macro expansion. Any generated unsafe glue must live in L1/L2 or build tooling rather than requiring authors to opt out. Keep raw escape-hatch examples separate.
2. Enable `unsafe_op_in_unsafe_fn`, require `# Safety` contracts on public unsafe APIs, document internal unsafe blocks, and retain public documentation checks.
3. Audit safe interfaces for invalid references, aliases, retained pointers, callback lifetimes, foreign mutation, stale handles, cross-task usage, use-after-free and resource transfer. Soundness must not depend on a destructor running; safe `mem::forget`, panic or early exit must not leave Rust-owned borrowed storage accessible to the OS.
4. Model task-affine resources as non-Send/non-Sync when appropriate; handle the lifetime of pending I/O, shutdown, signal ownership, message reply and cancellation. Do not free a resource from the wrong task in abnormal-exit cleanup.
5. Poll queued messages before sleeping; Exec signal bits are not message counts. Never lose pending messages when returning a single event. Use type-specific message guards and documented reply ownership rather than treating every port message identically.
6. Preserve existing crash cleanup behavior; explicitly document what can be recovered safely and what cannot. Do not unwind across foreign ABI boundaries. Shared-address-space corruption, external native code and hardware faults remain outside Rust's guarantees.
7. Push statically provable Amiga rules into types, constant evaluation, and compiler diagnostics. Validate remaining facts when resources are created, lists installed, or DMA ownership changes. Keep repeated frame, scanline, audio, and blitter paths free of redundant validation, allocation, copies, locks, and implicit synchronization. Pay unavoidable DMA completion costs at actual access or ownership boundaries. Measure code size, memory use, and representative execution time against equivalent C/raw Rust on target hardware or a controlled emulator; document meaningful overhead rather than promising literally zero overhead.

### Amiga-specific compiler assistance (planned)

Use Novus compiler diagnostics for Amiga rules that can be checked at compile
time. Warn about likely mistakes, reject provably invalid operations, and
explain the hardware or OS behavior and a useful fix. For example, a Copper
`WAIT` for line 50 after a `WAIT` for line 100 normally completes immediately;
warn when a static list makes that sequence look accidental, while allowing
intentional ordering. Consider similar checks for chip-memory DMA use, blitter
synchronization, and resident or interrupt context when the compiler has enough
information. Preserve Rust semantics and exact instruction order.

Diagnostics must also reach developers who use L2 directly or call the NDK
through L1. Recognize statically visible L1 calls, constant register writes,
and raw list data where possible; preserve an unrestricted unsafe path for
dynamic pointers, inline assembly, and intentional hardware tricks. `unsafe`
does not suppress useful warnings. Report the rule, target chipset or OS
assumption, and source location; avoid hard errors when intent or runtime
state cannot be proved. Compile-time checks must not silently reorder or
rewrite hardware operations.

Keep hardware rules consistent across compiler diagnostics and L2 validators.
For example, warn when a known blitter operation is followed by CPU access to
the same known buffer without a completion barrier, or when statically known
sprite or raw Copper DMA data is placed outside Chip RAM. L2 ownership and
checks at resource or state transitions handle unknown allocation provenance,
display state, task interleaving, and hardware completion. These checks
complement safe L3 APIs across Copper, blitter, Intuition, animation,
filesystems, sound, and other subsystems without making L3 mandatory.

### CPU baseline and runtime capabilities (planned)

Do not require developers to declare every minimum system requirement. Every
build must have an instruction-set baseline; default to 68020. The `cpu` package
setting and `-C target-cpu` must agree about the minimum CPU that can execute
ordinary program code. A build for 68040 may use 68040 instructions anywhere,
so it cannot claim 68020 compatibility. Check the selected baseline before any
newer instruction executes, or package the build so older machines cannot run
it. OS, chipset, FPU, and memory requirements may be declared for packaging
and diagnostics, but programs may instead query capabilities and adapt at
runtime. Free memory is inherently a runtime fact.

Support three deliberate optimization choices: one small baseline binary;
separate CPU-specific binaries; or a baseline binary with a few separately
compiled fast functions selected once after runtime CPU/FPU detection. Keep
startup, dispatch, and fallback code at the baseline CPU, with no feature test
inside each hot operation. Unknown or underreported CPUs use the baseline
path; detection must never guess a newer instruction set. Do not duplicate
the whole standard library to speed up one routine. CPU class and FPU
availability are separate capabilities; selecting 68040 must not imply
hardware floating-point codegen. A future baseline-preserving tuning mode may
improve scheduling without raising the minimum instruction set, but must be
measured on each CPU. Compiler and linker diagnostics should reject a declared
baseline lower than instructions required by unguarded code; specialized code
needs an explicit, checked dispatch path.

For operations with the same Rust behavior on different processors, hide
software and hardware implementations behind one stable target-runtime ABI.
Ordinary `f32`/`f64` arithmetic and `core`/`std` math must keep their Rust APIs;
do not require application authors to choose a CPU module. Where generated
baseline code already calls a helper, that helper may select a software or
verified FPU implementation after one capability probe. L2 provides safe
capability detection and higher-level subsystem backends; specialized code
and any unsafe dispatch remain below L3. Select by actual instruction and FPU
support, not `cpu >= 68040`: an 020 may have an external FPU, and later CPUs
are not guaranteed to implement every earlier opcode. Preserve the baseline
calling convention and floating-point behavior across backends.

Keep dispatch cost visible. A per-operation helper or indirect call may cost
more than a hardware instruction; for hot arithmetic loops, optionally
specialize a whole function and select it once. Include only backends that
show a measured win after accounting for code size and setup cost. Operations
without a useful hardware implementation stay software. Compiler and runtime
support for this design remains planned, not delivered by CPU selection alone.

The [processor difference inventory](cpu-differences.md) maps instruction
legality, floating point, caches, DMA, MMU, and detection to their compiler,
target-runtime, or L2 boundaries. Use it to choose measured specialization
points and support tiers.

## 5. Functional requirements

Priority: **P0** foundation/release blocker; **P1** full SDK and component workflows; **P2** broader tooling and ecosystem polish. Delivery phases in section 9 determine sequencing; P1/P2 are not all requirements for the first public preview.

### FR-01 — Independent compiler and binary distribution (P0)

Maintain pinned, reproducible Rust/LLVM revisions and a patch inventory. Keep language semantics compatible with upstream Rust. Target-specific changes should be isolated and tested; upstream contributions are optional, never a release dependency. Publish native binary toolchains for supported hosts with Cargo, target runtime/standard libraries, assembler, linker, archiver, disassembler and required host tooling. Preserve offline builds after setup where dependencies are already available. Record upstream revisions, build provenance and known limitations.

### FR-02 — LLVM-based C/ASM and linking (P0)

Use Rust and LLVM tools for M68k ELF generation, assembly, linking, and Amiga Hunk output. The Rust `amiga-link` driver composes LLVM MC, LLD, and `llvm-amiga-hunk`.

Validate M68k LLVM MC, Clang and LLD capabilities in the pinned fork; implement missing backend/linker support as needed. Preserve load-time Hunk relocations, code/data/BSS and CHIP/FAST placement, alignment and startup/entry conventions. Support native archives, library vectors and all required extension formats. Motorola syntax compatibility should grow with documented differences. C++ and broad libc support are later scope unless already implemented; do not advertise them prematurely.

### FR-03 — NDK and licensing (P0)

The preferred end-state is a ready-to-use SDK with pregenerated Rust bindings and, where authorized, C headers and assembly includes. `ndkgen` should become a reproducible maintainer operation, not a mandatory per-project build step. However, redistribution of mechanically translated NDK declarations, comments, Autodocs, examples and static library material must be reviewed separately; free download availability is not permission to redistribute.

- Obtain explicit permission where required, or establish another documented lawful redistribution basis. Do not assume generated bindings are automatically permissively licensed.
- Support a fallback setup that imports a user-supplied official NDK (or retrieves it only where permitted), generates bindings locally, and caches the result; disclose this prerequisite when applicable.
- Separate ABI facts/declarations from copyrighted text and implementations. Independently author documentation and runtime/link-library equivalents where appropriate; track provenance.
- Keep original NDK material and generated restricted content out of public artifacts until cleared. Do not redistribute NDK static libraries without permission; replace or explicitly require local copies for affected workflows.
- Audit Rust (MIT OR Apache-2.0), LLVM (Apache-2.0 with LLVM exception and any legacy components), Cargo, runtime, all dependencies and host tools against a permissive redistribution policy. Retain applicable notices, licenses and modification notices. Check trademarks and use Novus branding without implying official endorsement.
- Proposed license for original Novus code: `MIT OR Apache-2.0`; owner approval required. Generate SBOM/third-party notices and gate public releases on licensing review.

### FR-04 — Core safe SDK (P0)

Consolidate shared library ownership and Exec primitives into the dedicated L2
`amiga-exec` crate, with `amiga-core` compatibility re-exports during migration.
Introduce owned/borrowed ports, typed signals, appropriate message guards, safe request state handling and shared cleanup infrastructure. Preserve compact and standard runtime modes. Provide version checks and meaningful typed errors. Design composable event sources with nonblocking drain/poll and one combined Exec wait; support window, commodity, timer, device and ARexx events without busy-polling or unnecessary threads. Define registration lifetime and event-loop borrowing so handlers can safely mutate application/window state after events are returned.

### FR-05 — Native subsystem coverage (P1)

Provide safe consumption APIs and, where applicable, safe authoring APIs. Maintain a coverage matrix per subsystem and minimum OS version; document unsupported operations and explicitly unsafe operations.

| Subsystem | Required direction |
|---|---|
| Exec | Tasks, signals, ports, memory, libraries, devices, timers and safe asynchronous I/O. |
| DOS | Files, directories, assigns, streams, environment, locks, process operations and handler interaction. |
| Intuition/Graphics | Screens, windows, menus, input, drawing, bitmap/raster ownership and refresh. |
| BOOPSI/ReAction | Typed widgets, attributes and events; safe object creation, ownership adoption, mutation and disposal. |
| Commodities | Broker builder, typed command/input events, priorities, uniqueness, show/hide, hotkeys, filters and object-tree ownership. |
| Datatypes | Format recognition, decoding, presentation and applicable encoding; class/descriptor authoring. |
| ARexx | Safe command hosts and client interaction with correct reply/result ownership. |
| DOS handlers/filesystems | Typed packet dispatch, handle/lock tables, streams, metadata and filesystem operations. |
| Exec devices | Typed command dispatch, open/close, BeginIO/AbortIO, completion and request lifetime. |
| Libraries/classes | Native resident/vector/class boilerplate, ABI-safe exports and lifecycle management. |

The [Copper-first L2/L3 display API proposal](copper-api-design.md) starts the
cross-subsystem API design for native screens, windows, bitmaps, sprites, and
blitter use. It is a proposal, not implementation evidence.
The [OCS/ECS/AGA difference inventory](chipset-differences.md) maps native
palette, display, Copper, sprite, blitter, and Chip RAM capabilities to the
same layers; mixed custom-chip revisions require capability checks.

Use Commodities as the first new end-to-end consumer of shared primitives. Fix its known queue-before-Wait issue; never silently discard supported input events, and implement an inactive registration/build/activate path. Add hotkey and Exchange behavior tests. ReAction is another priority: ordinary safe applications should not need to supply raw BOOPSI pointers or arbitrary pointer-valued tags. Audit existing `safe` methods as well as explicit unsafe ones.

### FR-06 — Project templates and component authoring (P0/P1)

`novus new` creates a complete, buildable Cargo project with documentation, target configuration, safe author code and a runnable/useful example. Existing CLI and Workbench templates form the starting point. Each new component type is released only after it can load/run on AmigaOS and be consumed by native clients where relevant.

| Template | Deliverable / typical installation |
|---|---|
| `cli` | Shell executable, commonly `C:`. |
| `workbench` | GUI executable and `.info` icon. |
| `library` | Shared library, `LIBS:`; generated native consumer interfaces. |
| `device` | Exec device, `DEVS:`. |
| `handler` | DOS stream handler, `L:` plus DOSDriver/MountList. |
| `filesystem` | Filesystem handler, `L:` plus appropriate mount/registration metadata. |
| `commodity` | Exchange-compatible executable, optional `WBStartup` deployment. |
| `datatype` | Class and recognition descriptor, typically `Classes/DataTypes/` and `DEVS:DataTypes/`. |
| `boopsi` / `gadget` | Native class and registration/install metadata; class-specific directory. |
| `arexx` | ARexx-enabled native host application. |
| `resident` | Resident module with purpose-specific loading and installation rules. |

Generate resident structures, AutoInit where applicable, vector tables, entry/dispatch stubs, library/device/class initialization, open/close/expunge, version metadata, message replies and startup/shutdown. Respect component-specific task context, reentrancy, interrupt restrictions, allocator ownership, per-open vs shared state and ABI constraints. Components that cannot safely support arbitrary Rust behavior must expose a restricted, documented safe API, not conceal unsound assumptions. Extension code should implement traits or annotate exported functions; all glue should be generated or provided by the SDK.

### FR-07 — Bidirectional C and assembly interoperability (P0/P1)

- Compile and link mixed Rust, C and m68k assembly sources in the same Cargo project. Support static libraries/archives and calls in both directions under a documented ABI.
- Support inline M68k assembly in Rust through `core::arch::asm!` and whole-module assembly through `global_asm!` where needed. Document register operands, clobbers, CPU requirements and ABI obligations; test compilation, linking and native execution. These are explicit low-level escape hatches, not requirements for L3 users.
- Consume existing Amiga libraries through raw/generated bindings and safe wrappers as appropriate. Make native library calls with correct base register and argument registers.
- Generate C headers, SFD/FD where applicable, assembly include/LVO constants and consumer Rust bindings from a single canonical ABI manifest for Rust-produced libraries and devices.
- Exports use ABI-safe fixed-width types, explicit layouts, defined register/stack calling conventions, documented pointer ownership and error behavior. Reject unsupported Rust-only types at foreign boundaries rather than silently coercing them. No panics/unwind across foreign calls.
- Preserve public vector offsets, reserved slots, signatures and structure compatibility across compatible releases; reject accidental breaking changes. Document how intentional ABI revisions are made.
- Test C and assembly consumers of a Rust-produced shared library and Rust consumers of C/ASM functions and a native library; verify register preservation, relocations, alignment, mixed-language callbacks and return values.

### FR-08 — CLI and Cargo workflow (P0/P1)

Use Cargo as the primary project/dependency model; store Amiga-specific metadata under `[package.metadata.amiga]` or an equivalent documented schema. `novus` orchestrates native workflows without replacing Cargo. The following names are proposed interface contracts, to be refined after inspecting existing scripts.

| Command | Behavior |
|---|---|
| `novus setup` / `doctor` | Install/check target tools, SDK, optional local NDK and emulator configuration. |
| `novus new NAME --type TYPE` | Create a template project. |
| `novus build` | Build native Amiga artifacts with target CPU/OS and runtime settings. |
| `novus cc` / `asm` | Compile C or assemble native-compatible objects. |
| `novus run` | Build and launch using a configured emulator or target. |
| `novus test` | Run host tests and Amiga-native regression/integration tests. |
| `novus debug` | Launch/configure debugging; symbolize crashes. Source-level debugging is a later milestone, not a current guarantee. |
| `novus bindgen` / `export` | Generate import bindings and native consumer interfaces. |
| `novus icon` | Generate/inspect/edit `.info` assets. |
| `novus install` | Deploy to configured real or emulated targets with explicit destination and overwrite policy. |
| `novus package` | Generate Amiga-compatible distribution archives and optional Installer scripts. |

Replace fragmented build scripts with one installed Novus command. CLI should produce meaningful errors, support CI/noninteractive use, and clearly report artifact paths.

### FR-09 — Test, debug and deploy (P0/P1)

Build upon existing FS-UAE scripts, target tests, crash reporting and symbolization. Automate emulator startup, artifact staging, test execution, log collection and reliable shutdown using user-supplied licensed ROM/OS resources. Support a real/FPGA hardware deployment workflow with configurable transport and explicit targets. Preserve symbol artifacts matched to binary build IDs; provide useful error diagnostics and progressively add source-level debugging when technically supported. Do not bundle proprietary ROMs, OS images or emulator components without permission.

### FR-10 — Icons, packaging and Amiga Installer (P1/P2)

Support native `.info` icon metadata, tooltypes, stack size, default tool and classic planar normal/selected images; later add NewIcons/GlowIcons where supported. Generate icon assets from modern source images, with appropriate palette conversion and validation. Extend existing icon tooling instead of duplicating it.

Generate configurable native Installer scripts and Amiga-compatible LHA packages from project metadata. Support appropriate installation destinations for each project type, OS/library dependency checks, assigns, optional components, upgrades, backup/overwrite policy and rollback/uninstall where feasible. Preserve custom script overrides. Include documentation, licenses, catalog/assets and consumer SDK files when appropriate. Validate installation and upgrade on a disposable AmigaOS image, including paths with spaces and missing dependencies. The Installer interpreter itself need not be bundled; verify availability/licensing on the target.

### FR-11 — Optional visual development tools (P2)

Prioritize a cross-platform icon editor and resource tools. Later consider a visual Intuition/ReAction UI designer generating idiomatic safe Rust, localization/catalog editor, datatype descriptor editor, mount-definition editor, Installer designer, Hunk/ABI inspector and crash analyzer. Prefer editor/rust-analyzer integration over a custom IDE. Asset/project formats must be documented and usable headlessly by CLI/CI.

### FR-12 — Documentation and adoption (P0/P1)

Provide a single getting-started guide, installation instructions, architecture/ABI guide, API references, compatibility matrix, and complete examples for each project template. Teach Amiga-specific concepts in modern Rust terms without requiring decades of C knowledge. Include migration guides for existing C developers and examples mixing all three SDK layers. Documentation examples must compile in CI; avoid reproducing proprietary Autodoc text without clearance. Publish known limitations and a roadmap. Demonstrate real capabilities, not just Hello World.

## 6. Illustrative developer experience

These APIs and commands are proposed design targets, not claims about the current implementation. Refine signatures based on soundness and native OS constraints.

```sh
novus new mathutils --type library
cd mathutils
novus build
novus test
novus package
```

```rust
#![forbid(unsafe_code)]

use amiga::library::prelude::*;

#[amiga_library(name = "mathutils.library", version = 1, revision = 0)]
mod mathutils {
    #[export]
    pub fn add(a: i32, b: i32) -> i32 {
        a.wrapping_add(b)
    }
}
```

The resulting `.library` should be installable in `LIBS:` and usable by Rust, C and assembly callers. The macro syntax is illustrative: generated unsafe implementation must not conflict with the safe author's crate policy, and export metadata must be ABI-versioned.

```toml
[package.metadata.amiga]
type = "workbench"
name = "My Application"
cpu = "68020"
minimum-os = "3.2"
stack = 65536

[package.metadata.amiga.icon]
image = "assets/icon.png"
selected = "assets/icon-selected.png"
tooltypes = ["SCREEN=WORKBENCH"]

[package.metadata.amiga.installer]
destination = "SYS:Utilities/MyApp"

[package.metadata.amiga.package]
format = "lha"
```

A commodity author should implement behavior over typed events; a filesystem author should implement filesystem or stream traits; neither should decode raw packets or manage native message ownership in ordinary application code. Advanced authors retain documented raw access.

## 7. Acceptance criteria and release gates

| Gate | Required evidence |
|---|---|
| Native host distribution | On clean supported host installations, install binary toolchain and build a sample without external assembler/compiler/linker. No proprietary dependency silently bundled. |
| Native target execution | Shell and Workbench examples run in FS-UAE and on a real or FPGA 68020+ system; no compatibility runtime beyond documented native runtime. |
| Safe application path | Default CLI, GUI, and each released extension example compile with unsafe forbidden in author code; safe wrapper audit and negative compile tests cover ownership and task-affinity boundaries. |
| ABI | Automated C/Rust/ASM differential fixtures verify type layout, registers, stack, callbacks, relocations and mixed-language calls; stable library vectors verified across releases. |
| Resource handling | Tests cover allocation failure, partial initialization, early exit, repeated open/close, pending I/O, multiple queued messages, Ctrl-C, task affinity and crash cleanup within supported guarantees. |
| Extension authoring | For each advertised type, template builds unchanged, native OS loads it, a native client exercises its behavior, and unload/shutdown works where supported. |
| Packaging | Generated icon/archive/Installer script installs correctly on a clean licensed OS image; upgrade and failure cases tested; dependencies and install paths documented. |
| Compatibility | Published per-subsystem CPU/OS/library requirements, tested hosts/targets and known gaps; regressions in supported existing workflows rejected. |
| Performance | Record representative executable sizes, memory use and timings for equivalent C/raw Rust/high-level Rust; investigate substantial regressions and publish limitations. |
| Licensing | Reviewed license inventory, SBOM, notices, provenance and redistribution clearance or local-NDK fallback. No unresolved restricted content in distributed binaries/assets. |
| Documentation | All public APIs documented, links/examples checked, quickstart validated from a clean host. |

Regression tests should include the existing repository gate, host unit tests, generator fixtures, cross-builds, ABI differential tests, emulator tests, selected physical hardware tests, compile-fail safety tests, and packaging/install integration. Report actual results, not merely commands that were added. Define measurable size/performance thresholds after establishing a baseline rather than inventing arbitrary targets now.

## 8. Launch strategy and success measures

A first public developer preview may ship with limited, clearly documented subsystem coverage and a legally compliant NDK setup fallback. Do not market it as the complete development system until the corresponding release gates pass.

A strong full-product demonstration should include a safe ReAction application; a Rust shared library called by C/ASM; a useful commodity; a DOS handler; a datatype; and an installable Workbench package. Provide complete source and reproducible builds on supported hosts. The ideal developer journey is installation to useful native application in a weekend, without prior Amiga programming experience.

Track clean-host setup success, time to first native build/run, safe template coverage, native ABI regression pass rate, supported host/target coverage, installation success, binary-size/performance trends, and actual community adoption. Set numeric targets once initial measurements exist; do not use download counts alone as a proxy for developer success.

## 9. Implementation roadmap

| Phase | Deliverable / exit criteria |
|---|---|
| 0 — Audit | Inventory current repo, forks, generated ABI, tests and licenses; record baseline build and test results; write architecture/compatibility decisions. |
| 1 — SDK foundations | Canonical `amiga-exec` library/port/signal ownership, cleanup model, task affinity, safe/unsafe boundary documentation; preserve current examples through `amiga-core` compatibility re-exports. |
| 2 — Pilot and migration | Commodities pilot using L2; migrate Intuition/Graphics and ReAction safe paths, typed event handling and templates; prove new architecture on target. |
| 3 — Independent toolchain | LLVM assembler/C and linker/Hunk integration, mixed-language ABI validation, replacement of restricted build dependencies, native host builds; may proceed in parallel with phases 1–2. |
| 4 — Component templates | Shared library first, then devices, handlers/filesystems, Datatypes, BOOPSI/gadgets, ARexx and residents; native load/client tests per type. |
| 5 — Developer workflow and distribution | Unified CLI, binary distribution, emulator/deployment, debug and package/Installer integration; NDK/legal clearance gate applies throughout. |
| 6 — Ecosystem polish | Visual editors, richer OS APIs, improved debugging, localization and broader compatibility. |

## 10. Implementation-agent instructions

1. Work incrementally on a dedicated branch; do not rewrite or delete working code wholesale, or merge to main without review. Inspect the current repository and follow its contributor/build conventions first.
2. Treat the three-layer boundary, native ABI correctness, safe-by-default developer experience and permissive redistribution as architectural invariants. Add architecture decisions and tests before large migrations.
3. Start with an audit and a scoped first implementation: consolidate core ownership/port/signal primitives, preserve abnormal-exit semantics, and migrate the Commodities broker as a vertical slice. If the broker is not yet committed, locate the current source or build a minimal verified pilot without overwriting uncommitted work.
4. Keep compatibility with existing public APIs and applications where practical; document migration when an unsafe or unsound API must change. Do not preserve unsoundness for compatibility.
5. Add tests and examples in the same change as implementation. Run the relevant existing regression gate, and report unavailable NDK/ROM/toolchain/hardware or failed tests explicitly. Never claim untested compatibility or licensing permission.
6. Maintain a requirements/coverage checklist mapping changes to this PRD. For each milestone provide implementation summary, changed files, tests/results, known gaps, ABI and licensing implications, and next steps.
7. Escalate genuinely blocking decisions: NDK rights, licensing choices, target compatibility changes, ABI-breaking changes, and major dependency additions. Continue independent nonblocked work rather than making unsupported assumptions.

## 11. Open decisions

- Keep Novus branding across repository, installed command, packages, and documentation; retain descriptive `amiga-*` crate names.
- Confirm minimum supported OS per subsystem, host architecture rollout and whether 68000 support becomes a future project.
- Establish redistribution basis for NDK-derived bindings, documentation and headers; confirm original Novus license and third-party policy.
- Select and validate final M68k linker implementation and Hunk conversion boundary; audit current LLVM/Clang/LLD capabilities and existing `amiga-hunk` code.
- Define native extension runtime/allocator/panic constraints, export manifest format, calling conventions, safe task-affinity and crash cleanup model.
- Decide whether the unified event loop uses owned registrations, scoped borrows or another sound pattern; avoid committing to illustrative APIs before testing.
- Define first public preview scope and benchmark baselines; choose emulator/real hardware deploy integrations and visual tool framework after core workflows are established.

**Product north star:** Preserve the machine. Modernize the development experience. A classic Amiga should be a first-class target for contemporary developers, while existing Amiga programmers retain all the power and control they have always had.
