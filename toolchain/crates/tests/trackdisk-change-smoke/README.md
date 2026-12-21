# Trackdisk media change fixture

Copy `trackdisk-change-smoke.device` to `RAM:OU21/`. Run
`deviceprobe --trackdisk-changes` with a 65,536-byte stack. Unit zero
provides simulated media. Unit one refuses its first sample.

The probe opens two handles, registers both notification interfaces, and
checks that an idle change reaches both clients. It removes the modern
registration, triggers another change, and checks that only the legacy
client receives it. Four rounds exercise immediate removal, abort, flush,
reset, final close, startup failure, expunge, and free-memory accounting.

Two private 512-byte RAM sectors exercise the shared write handler for ten
standard, extended, TD64, and NSD write and format commands. The probe
reads both sectors after each command, checks their contents, and verifies
rejection of partial sectors, out-of-range addresses, and stale requests.

The separate `deviceprobe --cd-media-changes` test requires Miggy1200,
the Rust CD resident in `RAM:OU21/`, and the installed native CD device.
Launch from RAM and close the CD drawer. Start with disposable volume
`WATCHCHECK`. After the Rust driver ejects it, select `SCSIPORT21`
within four minutes. The probe checks the replacement label, ejects it
through the native driver, and verifies the change count at each step.
