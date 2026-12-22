# Amiga callback ABI check

Build with `python3 toolchain/build-executable-llvm.py cli fastcallprobe`.
Run the Hunk on a 68020 Amiga with a 65,536-byte Shell stack. The probe uses
indirect calls for SANA-II copy and filter callbacks, a Picasso96 register
frame using D7 and A0, and the Exec FindTask vector. The vector result must
match the NDK binding for the current task.

The companion [RAM trackdisk fixture](../trackdisk-change-smoke/README.md)
invokes real Exec interrupt servers and checks removal and expunge. On
2026-12-22 both probes passed on Miggy1200 and in FS-UAE with Kickstart 3.1
and 3.2. The ten write and format commands targeted two private RAM sectors.
Both host distributions also passed all 16 RUN lines in the 11 LLVM M68k
regression files shipped with the calling convention changes.

Miggy1200 output:

```text
PASS m68k-fastcall copy and filter; Amiga regframe and Exec FindTask vector
ABI_RC 0
PASS ten RAM write/format aliases, readback, neighboring sector, partial, past-end, wide offset and stale requests
PASS trackdisk polling, quick update, simultaneous legacy and modern subscribers, removal, abort, flush, reset, refused unit, final close and expunge
GUARD_RC 0
```

| Hunk | Bytes | SHA-256 |
| --- | ---: | --- |
| fastcallprobe | 65624 | d56b10a64f877b82b1215940495955cbc12195b4611cc4e4bd036f259f5c9e2d |
| deviceprobe | 146192 | 24dc84e48205675b2eabfee39dde5b1eee024de5880ad9785f5a05201a441a7d |
| trackdisk-change-smoke.device | 8736 | 5b610747e0cce8d0bc8aa61703ecff7daa84c60f5453e14d76a4cc4bc45ac623 |
