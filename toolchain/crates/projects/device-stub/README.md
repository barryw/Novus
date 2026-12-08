# {{PROJECT_NAME}} Exec device

`src/lib.rs` defines a synchronous Exec device without unsafe application code.
`#[amiga_device]` supplies name and version; each `#[command(N)]` function
handles one command number and returns an `IOERR_*` status (`0` means success).
Unknown commands return `IOERR_NOCMD`. Default lifecycle accepts unit zero,
tracks opens and delayed expunge, and replies to completed requests unless
`IOF_QUICK` is set. The starter acknowledges `CMD_RESET` and controls no hardware.

Build from the Novus repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py device {{PROJECT_NAME}}
```

Output: `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.device`.
Install in `DEVS:` and open with Exec `OpenDevice`. A device is a resident
module, not a Shell command. `#[amiga_device]` currently handles synchronous
commands without request payloads. `#[command]` handlers must be public,
safe `fn() -> i8` functions. Command numbers must be unique.

For buffer I/O, multiple units, asynchronous completion, stateful open/close,
or custom vectors, use `amiga_core::resident::DeviceHooks` and
`amiga_core::export_device!` with a `resident-llvm.s` override. This lower
layer exposes raw `IORequest` and lifecycle hooks. It requires explicit
pointer validation and unsafe code; inspect `amiga-core/src/resident/guide.md` and
`resident/device-llvm.s` before implementing deferred I/O. The LLVM builder
rejects legacy `resident.s` so an old vasm source is never linked silently.
The commented trait in `src/lib.rs` lists every hook. To use it, replace the
macro module, remove `#![forbid(unsafe_code)]`, and add `amiga-core` (with
`default-features = false, features = ["resident"]`) and `amiga-sys` path
dependencies to `Cargo.toml`.

Validation: `toolchain/smoke/test-resident-device-fsuae.py` opens device in
FS-UAE, sends supported and unsupported commands, and closes it. Apollo and
real 68k hardware runs remain required for release certification.
