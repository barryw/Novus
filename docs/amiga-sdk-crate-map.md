# Amiga SDK crate map

The SDK in `toolchain/crates` is three API layers in three crates, plus the
proc-macro crate Rust requires to be separate.

```text
app -> amiga (L3) -> amiga-core (L2) -> amiga-sys (L1)
          \-------- amiga-core used directly --------/
```

| Crate | Layer | Contents |
| --- | --- | --- |
| `amiga-sys` | L1 | Raw NDK bindings generated from `AMIGA_NDK`: library vectors, structures, constants, `amiga.lib` helpers; bundled Miggy1200 netdev v1 types and constants; reviewed Picasso96 mode and pixel vectors from its external FD; reviewed owned `input.device` event request. Raw operations require explicit `unsafe`. |
| `amiga-core` | L2 | Native ownership and behavior; all FFI and unsafe code above L1. |
| `amiga` | L3 | Application API, `#![forbid(unsafe_code)]`. Re-exports L2 types and adds `args` (with the `ReadArgs` and `ToolTypes` derives), safe `timer.device` requests, `layout`, `prelude`, `version_cookie!`, and the resident authoring attributes. |
| `amiga-macros` | — | `#[amiga_library]`, `#[amiga_device]`, `#[amiga_class]`, `#[amiga_datatype]`, `#[amiga_handler]`, `#[arexx_host]`, the `ReadArgs` and `ToolTypes` derives, and `sprite!`, `copper!`, and `include_ilbm!`; use them through the `prelude` of `amiga::library`, `amiga::device`, `amiga::class`, `amiga::datatype`, `amiga::handler`, and `amiga::arexx`, and through `amiga::args` and `amiga::game`. |

## `amiga-core` modules

| Module | Scope | Host build |
| --- | --- | --- |
| crate root | Exec libraries, `Dos`, files, device I/O, workers, semaphores, instance ports, argument parsing | `parse_command_line`, `parse_decimal_u32` |
| `args` | `ReadArgs` and icon tool types behind `#[derive(ReadArgs, ToolTypes)]` (feature `alloc`) | templates, tool type parsing |
| `display` | `Exec`, `Graphics`, `Intuition`, safe Picasso96 mode inventory, bounded private-screen pixels, windows, screens, `Canvas`, exit cleanup of leaked windows | no |
| `hardware` | CPU, FPU, and chipset classes; Miggy1200 wheel, RTG status/front-porch controls, and network FPGA diagnostics guarded by active card registration and register identity | no |
| `audio` | Paula's channels through `audio.device`: allocation by precedence, 8-bit samples in chip RAM, volume, rate, repeats, finished and stolen voices, exit cleanup (feature `std` or `runtime`; copying samples into chip RAM needs `std`) | no |
| `mem` | Chip/Fast memory allocator (feature `std`) | no |
| `reaction` | ReAction class libraries, owned BOOPSI objects, section `Flow` | no |
| `commodities` | Commodities broker and event loop | no |
| `handler` | DOS handlers: `FileSystem`, its packet loop, raw `serve` | paths and names |
| `arexx` | ARexx host ports, ReadArgs-style command templates | parser and dispatch |
| `bsdsocket` | TCP over `bsdsocket.library` | no |
| `netdev` | Tracked native netdev v1 control attachment and copied TX ownership through STOP/DETACH | no |
| `sana2` | Owned Miggy1200 SANA-II control requests for query, counters, event abort, and guarded resident unload; other drivers need packet callback ABI | no |
| `nfs` | NFSv3 export discovery codec; `discover` over `bsdsocket` | codec |
| `blockdev` | Block devices, SCSI queries, disk discovery | pure helpers |
| `mount` | `expansion.library` DOS mounts | no |
| `rdb` | Rigid Disk Block model | yes |
| `hunk` | Hunk load-file inspection | yes |
| `fileops` | `FileOps` settings I/O; `DosFiles` on AmigaDOS | `FileOps` |
| `qoi` | Streaming QOI decoder | yes |
| `runtime` | Allocator, panic handler, exit cleanup for compact `no_std` programs (feature `runtime`) | no |
| `resident` | Library, device, class, and ROM resident hooks and export macros; the runtimes of `#[amiga_class]` (`resident::class`) and `#[amiga_datatype]` (`resident::datatype`) (feature `resident`) | no |

`amiga-sys` is a dependency of `amiga-core` and `amiga` only when building for
m68k. The host build of both crates is their pure code, so `cargo test
--target <host>` runs its unit tests. The showcases use `amiga::layout` this way.

## Features

- `amiga`: `std` (default) enables `amiga-core/std`; `compact` enables
  `amiga-core/runtime` for `no_std` programs; `resident` enables
  `amiga-core/resident` for `#[amiga_library]`, `#[amiga_device]`, BOOPSI class,
  and datatype crates (`amiga::class`, `amiga::datatype`).
- `amiga-core`: `std`, `runtime`, `resident`. `runtime` and `resident` each
  define the program's panic handler, and `runtime` its global allocator;
  `resident` with `alloc` defines an Exec global allocator. Enable at most one
  of `runtime` and `resident`, never with `std`. Build one package at a time
  (`cargo build -p NAME`); a whole-workspace build unifies these features.

## Rules

- L3 has no unsafe code. New native operations go into `amiga-core` with their
  safety arguments; `amiga` re-exports or composes them.
- `amiga-core` does not depend on `amiga`. A subsystem is a module, not a crate.
- Raw access through `amiga::sys` stays available; document when it
  invalidates a safe handle.
- Pure modules stay free of OS calls so they build and test on the host.

Planned subsystem work is tracked in `toolchain/PRD_COVERAGE.md`; design notes
for later APIs are in [exec-api-design.md](exec-api-design.md),
[display-screen-window-api.md](display-screen-window-api.md), and
[copper-api-design.md](copper-api-design.md).
