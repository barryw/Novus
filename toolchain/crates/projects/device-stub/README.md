# {{PROJECT_NAME}} Exec device

`src/lib.rs` defines an Exec device without unsafe application code.
`#[amiga_device]` supplies name and version; each `#[command(N)]` function
handles one command number. `N` is a number or `CMD_RESET`, `CMD_READ`,
`CMD_WRITE`, `CMD_UPDATE`, or `CMD_CLEAR`. A handler takes, each optional and
in this order, the unit state (`&mut Unit`), `io_Offset` (`u32`), and
`io_Data` as `&[u8]` or `&mut [u8]` of `io_Length` bytes. It returns an
`IOERR_*` value (`0` is success), `Result<(), i8>`, or `Result<u32, i8>`
whose `Ok` sets `io_Actual`. The starter acknowledges `CMD_RESET` and controls
no hardware.

Each open unit has an Exec task that runs queued requests in order and
replies to them, so `SendIO`, `WaitIO`, and `AbortIO` work as on any device.
`#[command(N, quick)]` handlers run at once inside `BeginIO` when the unit is
idle; they may run in the caller's task or an interrupt, so they must not
wait, allocate, or call DOS. The runtime handles `CMD_STOP`, `CMD_START`,
`CMD_FLUSH`, and `NSCMD_DEVICEQUERY`; `CMD_RESET` restarts the unit and aborts
its queue before its handler runs. Unknown commands return `IOERR_NOCMD`.

Options: `unit = Type` (state of one unit, made by `Default` on its first
open and dropped on its last close), `units = N` (unit numbers 0 to N-1,
default 1), `exclusive` (one opener per unit; others get `IOERR_UNITBUSY`),
`device_type = N` (for `NSCMD_DEVICEQUERY`), and `stack = N` (unit task
stack, default 4096 bytes).

Build from the Novus repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py device {{PROJECT_NAME}}
```

Output: `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.device`.
Install in `DEVS:` and open with Exec `OpenDevice`. A device is a resident
module, not a Shell command. Once a device is published, a command number
never changes meaning; add new commands with new numbers.

For custom vectors or hardware interrupts, use
`amiga_core::resident::DeviceHooks` and `amiga_core::export_device!` with a
`resident-llvm.s` override. This lower layer exposes raw `IORequest` and
lifecycle hooks. It requires explicit pointer validation and unsafe code;
inspect `amiga-core/src/resident/guide.md` and `resident/device-llvm.s`
first. The LLVM builder rejects legacy `resident.s` so an old vasm source is
never linked silently. The commented trait in `src/lib.rs` lists every hook.
To use it, replace the macro module, remove `#![forbid(unsafe_code)]`, and add
`amiga-core` (with `default-features = false, features = ["resident"]`) and
`amiga-sys` path dependencies to `Cargo.toml`.

Validation: `crates/tests/deviceprobe` exercises queued, aborted, and quick
I/O, units, and expunge against `device-async-smoke.device` on an emulator or
Amiga.
