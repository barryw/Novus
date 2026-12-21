# Rust project type status

`new-project.sh` scaffolds all nine project kinds. `build-executable-llvm.py`
builds Shell, Workbench, commodity, and handler programs with packaged Rust,
LLVM MC, LLD, and `llvm-amiga-hunk`. `build-resident-llvm.py` builds libraries,
devices, BOOPSI classes, datatypes, and ROM resources with the same LLVM tools.
Both build paths work on macOS arm64 and Linux x86_64. `crates/build.sh` and
`crates/build-resident.sh` now dispatch to these LLVM builders.
Every starter forbids unsafe code in its application crate. Using raw NDK
operations requires deliberately removing that guard and writing an explicit
unsafe block; ordinary applications can stay in the owned SDK APIs.

For a Cargo package with several programs, select one by name:

```sh
python3 toolchain/build-executable-llvm.py cli rtg-hdmi-front --project-dir ./rust-hdmi-front --bin hdmi-front17
```

The builder prints the selected Hunk's path. Its `.sym` and `.stack` files use
the same basename. Omitting `--bin` selects the binary named after the package.

| Type | Starter | LLVM artifact | Native execution evidence |
| --- | --- | --- | --- |
| Shell | `cli-stub` | Hunk on Mac/Linux | FS-UAE prints expected output without stack warning; vamos output passes but reports a stack warning not reproduced in FS-UAE |
| Workbench | `first-app` | Hunk + icon on Mac/Linux | Pending window and Workbench launch check |
| Commodity | `commodity-stub` | Hunk + icon on Mac/Linux | Pending full OS with `commodities.library` |
| Shared library | `library-stub` | Resident Hunk + FD, SFD, C headers, LVO lock on Mac/Linux | Two libraries loaded, vectors called, and closed in vamos; per-opener state, register arguments from a clang C client, open counts, expunge, and memory pass in FS-UAE on Kickstart 2.04 and 3.2 |
| Exec device | `device-stub` | Resident Hunk on Mac/Linux | `OpenDevice`, supported/unknown `BeginIO`, `CloseDevice` pass in FS-UAE; `deviceprobe` passes queued, aborted, flushed, and quick I/O, units, exclusive units, `NSCMD_DEVICEQUERY`, expunge, and memory on Kickstart 2.04 and 3.2 |
| DOS handler | `handler-stub` | Handler Hunk, `L:` file, and `DEVS:DOSDrivers` mount file + icon on Mac | FS-UAE KS 3.2: `ramfs-handler`, `upper-handler`, and `handler-stub` mount from their dropped files and pass Shell, `std::fs`, and `Mount SHUTDOWN` checks; KS 2.04 passes the same checks through a MountList |
| BOOPSI class | `boopsi-stub` | `NAME.image`, `.gadget`, or `.class` Hunk on Mac/Linux | Image and gadget classes opened from `SYS:Classes`, objects made by class ID, attributes, drawing read back, methods, steady memory: FS-UAE Kickstart 3.2, 3.0, 2.04 |
| Datatype | `datatype-stub` | Class Hunk + DTYP on Mac/Linux | Identification, decoding, pixels read back, truncated file refused, MultiView display: FS-UAE Kickstart 3.2 |
| ROM resource | `rom-stub` | Resident Hunk on Mac/Linux | `InitResident`, `OpenResource`, value, removal, unload pass in FS-UAE |

Library and device starters keep only safe macro definitions active. Commented
trait examples list lower-level lifecycle hooks and explain when to replace the
macro path. BOOPSI and datatype starters are safe `#[amiga_class]` and
`#[amiga_datatype]` definitions. ROM starter comments its optional initializer. Shell,
Workbench, commodity, and handler starters annotate optional behavior.

`#[amiga_library]` creates ordered Exec exports with register arguments,
optional per-opener bases, and generated `.fd`, `.sfd`, clib, proto, and
inline headers in `NAME-dev/`. `#[amiga_device]` creates units served by
their own tasks, with safe payload slices, quick I/O, `AbortIO`, and the
standard commands. `#[amiga_class]` creates a BOOPSI class with instance
data, attributes, handlers, and methods. `#[amiga_datatype]` creates a picture
datatype and its descriptor from a decoder function.
`amiga_core::resident::{LibraryHooks, DeviceHooks, ClassHooks}` remain
full-control paths for custom vectors, raw dispatchers, and hardware interrupts.

## Fallible device unit creation

By default, a generated device creates its unit state with `Default`. A device
that must acquire hardware or reject absent units can supply a constructor in
its `#[amiga_device(..., unit = CdUnit)]` module.

```rust
#[on_open]
pub fn open(number: u32) -> Option<CdUnit> {
    if number != 0 { return None; }
    CdUnit::try_open()
}
```

The constructor runs on the opener's stack. Keep large scratch buffers out
of that stack. Returning `None` releases the reservation and returns
`IOERR_OPENFAIL`; a later open can retry. Other openers of the same shared unit
reuse its state after initialization. A same-unit open during construction
returns `IOERR_UNITBUSY`. The last close drops the state. A constructor panic
uses the resident panic policy and prevents further opens until expunge.

A command may take a final `&mut amiga::device::Request` instead of offset
and buffer arguments. On Miggy1200, CD and SD devices share a single DMA
register bank. Keep a `MiggySdBus` in unit state and call
`request.with_sd_bus(&bus, || { ... })` for an operation that needs exclusive
access. This uses the native driver's published semaphore. Inline handlers
receive `MiggySdBusError::WrongContext` before a wait. The unit worker
releases the semaphore when the callback returns or the resident catches a
panic. A legacy driver without the shared lock causes `open()` to fail.

`deviceprobe` checked worker acquisition, inline refusal, independent Exec
reacquisition after normal return and panic, and free memory after expunge on
FS-UAE Kickstarts 3.1 and 3.2 and on Miggy1200 (AmigaOS 3.2.3). This check
covers ownership of the register bank. It does not issue a DMA transfer.

### Block storage commands

A handler can carry multiple `#[command(...)]` attributes to implement related
command numbers with one function. Each attribute retains its own quick flag.

A block driver can pass its logical sector size, capacity, and media change
count to `Request::read_blocks` or `write_blocks`. These methods decode
standard trackdisk, TD64, and NSD offsets and validate the request before
calling the handler with a starting sector and a bounded buffer. Read output
uses `MaybeUninit<u8>` because an Exec caller may supply fresh memory.

On Miggy1200, keep `MiggySdDma` in unit state. `open_sd(number)` and
`open_cd()` bind the transport to its unit. Transfers have no unit argument,
and a CD handle rejects writes. Use `cd_media_request` to
obtain a CD generation and capacity in 512-byte transport sectors. A CD
logical block contains four such sectors. Within the read callback, use
`read_blocks_into` to fill the caller's buffer. The worker owns the timer used
for DMA waits and closes it before its task exits. The transport holds the
shared SD/CD semaphore until the engine is idle and cache maintenance ends.
For CD eject, pass the queued request's DMA worker to `MiggySdDma::eject_cd`.
It returns whether a disc was present. An empty drive needs no firmware
command. The worker uses the Wi-Fi tools' native Companion semaphore, checks
the firmware reply token, and verifies the drive is empty before reporting
success. SD units reject this operation. `Request::length` reads the scalar
load/eject parameter without requiring an `io_Data` buffer.

See the [native storage check](crates/tests/storage-dma-smoke/README.md).

### Trackdisk media changes

Add the `trackdisk_changes` flag to `#[amiga_device]` and implement
`TrackdiskMedia` for the unit. In `refresh_media`, sample the drive using
the supplied DMA worker. In `change_count`, return the cached generation.
The first open waits for the initial sample and fails if the unit cannot
start polling. Subsequent poll errors preserve the last published count.

The SDK checks for changes about once per second while the unit is open
and publishes count changes observed by command handlers. It implements
`TD_CHANGENUM`, `TD_ADDCHANGEINT`, `TD_REMCHANGEINT`, and legacy
`TD_REMOVE`. Native clients keep the interrupt descriptor and its callback
data live throughout registration. Submit ADD asynchronously, then reuse
the same request for REM and wait for the reply before freeing it. Clear a
legacy registration by passing a null pointer to `TD_REMOVE`.

See the [notification fixture](crates/tests/trackdisk-change-smoke/README.md).

### Direct SCSI commands

Use `Request::scsi` inside an `HD_SCSICMD` handler. The callback receives
the command descriptor and sense mode, the data phase, a bounded sense
writer, and an optional DMA worker. `ScsiData::ToDevice` exposes initialized
input bytes. For `ScsiData::FromDevice`, append a control reply with
`output.write(bytes)`, initialize an exact prefix with `append_zeroed`, or
pass the output to `read_sectors` for direct Miggy1200 DMA. Bytes past the
returned prefix retain their original contents.

Return `ScsiCompletion` with Exec error, SCSI status, and the consumed
command and data lengths. The runtime bounds both counts and sets
`scsi_SenseActual` from the bytes appended to the sense writer. It checks
the request header, command record and buffer ranges before invoking the
handler. As with other Exec commands, native callers must supply live
storage for their advertised pointers throughout the request. Trackdisk
drivers can use `Request::write_drive_geometry` for a checked NDK geometry
reply.

## Changing a published library

Clients compile each function's LVO into their code: -30 for the first
`#[export]`, then -36, -42, and so on, after Open, Close, Expunge, and a
reserved vector at -6 to -24.

- Add new functions only at the end, and raise `version`.
- Never reorder, remove, or insert in the middle, and never change a published
  function's arguments, registers, or result. A changed function is a new
  function at the end. To retire one, keep its slot as a stub that returns an
  error, marked `#[export(private)]` (private in the `.fd`).
- A public base structure only grows at the end.
- Devices: a published command number never changes meaning.

The LVO lock enforces the library rules. Publish by copying `NAME-dev/NAME.lvo`
from the build into the project directory and committing it; any change to a
locked function is then a compile error that names the function and the fix.
After adding functions at the end, copy the new lock over the old one. A
deliberate break needs a new library name, not an edited lock.

## Release gates

Do not claim commodity or Workbench lifecycle support until native
checks pass. Miggy1200 hardware runs and CPU-specific
optimization are separate release gates.
