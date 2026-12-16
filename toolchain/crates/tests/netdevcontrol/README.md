# netdev control probe

Safe compact Rust fixture for `amiga::netdev::NetDevControl`. It opens the
Miggy1200 netdev unit, checks v1 capabilities, reads link and idle counters,
explicitly stops and detaches,
then reattaches and deliberately forgets the second owner. The program exit
hook must stop and detach that owner; a second process launch verifies it.
The application forbids unsafe code. It never starts packet delivery or
allocates DMA memory.

Build with `AMIGA_NDK` set:

```sh
python3 toolchain/build-executable-llvm.py cli netdevcontrol
```

FS-UAE with no device prints `NETDEV_CONTROL_OPEN_FAIL` and returns 20.
Miggy1200 with its guest network active prints `NETDEV_CONTROL_BUSY`. For the
positive test, use `RemoveNetInterface Miggy1200` without `FORCE`, run probe
twice, then restore `AddNetInterface DEVS:NetInterfaces/Miggy1200 TIMEOUT=30`
and confirm `netinfo` reports `UP`. The 2026-12-16 board run passed both
launches, restored the DHCP interface, and left board settings unchanged.
The link/stats and closed-state Hunk measured 8,508 bytes (previous
control-only probe: 7,352). Both board launches passed after those checks;
ISO SHA-256
`29006da47b1f14ebf63150129a43a5dbbbaf26c17f51df4c9c958fc5118a2c4a`.
This probe is not functionally comparable to
the full C `NetDevDiag`, so no C/Rust speed or size ratio is claimed.
