# Miggy1200 storage DMA check

This test resident opens the shared storage controller without mounting
partitions. Unit 0 reads from the board's first SD unit. Unit 2 reads from
the selected CD image. Opening a transport binds it to that unit for its
lifetime. The test client opens the installed C providers
(`scsi.device` unit 0 and `miggy1200cd.device` unit 0) as references.
Its only write request goes to the Rust fixture's read-only CD unit and
must report write protection.

Build with the normal Novus toolchain from the repository root:

```sh
python3 toolchain/build-resident-llvm.py device storage-dma-smoke --project-dir toolchain/crates/tests/storage-dma-smoke
python3 toolchain/build-executable-llvm.py cli deviceprobe --project-dir toolchain/crates/tests/deviceprobe
```

Copy `storage-dma-smoke.device` into `RAM:OU21/` and the probe into RAM.
On Miggy1200 select a disposable ISO with a primary volume descriptor at
logical block 16 and at least 256 transport sectors. Use a 65,536-byte Shell
stack, then run `RAM:deviceprobe --storage-dma`. On FS-UAE without a Miggy
storage controller use `--storage-dma-absent`.

The probe compares every returned byte and both guard regions. For each
unit it tests a single logical block and a transfer one block larger than
64 KiB, with even and odd destination addresses. It checks the last logical
block when a 32-bit byte offset can reach it. Extended-command cases cover
legacy TD64 and NSD reads, ETD changes, and rejection of a high offset
beyond the medium. Timings exclude comparison and buffer initialization.
Each pair alternates provider order, with one warm-up pair excluded.

The register protocol and address checks follow the A1200 project's
`amiga/disk/nanomig_transport.c` and `nanomig_range.h`. The original
sd-lide framework credits Matthew Harlum and Dennis van Weeren.
[Storage port license](../../amiga-core/src/resident/COPYING.miggy-storage).

### Miggy1200 results, 2026-12-21

The 10,568-byte test resident (SHA-256
`b355ceb5b8de3f94dc6d35bb404789b941d6176f0f25a4dc03a3ab2bb00b60e4`)
passed SD and CD read parity, CD write protection, and 48 open/read/close
cycles. The two post-expunge memory checkpoints both returned 23,054,960
free bytes. The general resident lifecycle suite passed three consecutive
runs. FS-UAE with Kickstart 3.1 and 3.2 passed the absent-hardware and
resident lifecycle checks.

| Medium | Read length | Destination address | C median | Rust median |
| --- | ---: | --- | ---: | ---: |
| SD | 66,048 bytes | Even | 24.639 ms | 25.465 ms |
| SD | 66,048 bytes | Odd | 124.073 ms | 94.864 ms |
| CD | 67,584 bytes | Even | 25.019 ms | 26.153 ms |
| CD | 67,584 bytes | Odd | 124.659 ms | 96.528 ms |

The timed operation includes the Rust fixture's per-request geometry check.
These medians describe the tested implementations. Equivalent C safety has
not been established. The [board output](hardware.txt) also includes
single-block medians. The fixture size covers only the commands above.
Successful SD writes, controller fault recovery, and boot qualification
remain open. A permanently busy controller can hold the bus until reset.

### Memory sampling on Miggy1200

A first run of the general resident probe sometimes showed 264 fewer free
bytes after expunge. A paired trace repeated the same workload twelve times
with each set of resident Hunks. Chip RAM was constant. Immediately after
forcing expunge, Fast RAM returned to the same value on every cycle of each
build. After 200 ms both builds showed 264 fewer bytes, including the
previously released residents. The trace did not identify the owner of that
allocation. The probe now takes the free-memory reading under the same Exec
Forbid as the expunge and retains its exact-equality requirement.

The [paired memory trace](memory-trace.txt) lists free (Chip, Fast) bytes
before exercise, after exercise, immediately after expunge, 20 ms later,
and 200 ms later. BASELINE uses the previously released resident Hunks.
