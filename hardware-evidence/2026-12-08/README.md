# Miggy1200, 2026-12-08: standard library tests, ndk check, showcases

Runs on the Miggy1200 (68020, no FPU, AmigaOS 3.2 with icon.library 51,
Workbench and MiggyDesktop running, up two days at the time). Each run's
files came from a CD image; the runner typed every command into a
full-screen Shell, and afterwards ejected and deleted the image.

## Final run: everything on the current code

ISO SHA-256 `cfbc4320186324ca857f1926480cad8e03e4d8a0dfe573945f1ca51a60d70da2`.
The board settings matched the pretest snapshot afterwards.

| File | Bytes | SHA-256 |
|---|---|---|
| `stdcheck` | 2,169,324 | `f65eba4e28933cfd101ccfc940ca25ffc2fe5075800464ddd0f5020dafc9f94a` |
| `sysmon` | 356,356 | `554d9cc9751f2f6a06a53866f49a2183146ac1cf42177f3e1fe89d113fb74c47` |
| `filer` | 432,840 | `281c58108af59a3a11d0afd683d89aac0dfdf42b2de014e83e4218f0a7b83a03` |
| `hotkeys` | 422,232 | `39a6bf2affcfcb2e787664b27bc30a6dac60673ea02081cb431ace54cec9aaa8` |
| `fontbook` | 412,992 | `cfe8c1b3c781366c9ebca5240d1f5562b73cc793b0842bbd0177b6ebc3fb2f38` |
| `iffview` | 311,088 | `c571b381796d0ea75c22738cc4b041d6977fd04aea1f0aa473f0feda076a1e0e` |
| `zmachine` | 241,712 | `ea39d7ed4081ffc68ad97ccbcbe9a84129217b972c559f144a94e5f86b03f62e` |

| Run | Result |
|---|---|
| `stdcheck --novus-check ndk >RAM:n.txt`, then `Search` for FAIL and `PASS ndk` | [`PASS ndk`; the only line with "fail" in it is the graphics check's "operation did not fail"](ndk-pass.png) |
| `sysmon --selftest` | [PASS, including real clicks through input.device](sysmon.png) |
| `filer --selftest` | [PASS](filer.png) |
| `hotkeys --selftest` | [PASS, 31 steps, Save Settings included](hotkeys.png) |
| `fontbook --selftest` | [PASS](fontbook.png) |
| `iffview --selftest` | [PASS, 65 steps, 0 skipped](iffview.png) |
| `zmachine czech.z5 <NIL:` | [406 passed, 0 failed, 19 print tests](zmachine-czech.png) |
| `zmachine --screen 40 praxix.z5` with `all` and `quit` redirected | [All tests passed; the program's own 320x200 screen opened and closed, and the Shell came back](zmachine-praxix-screen40.png) |

Every command returned to the Shell without a Guru.

## How the final run came about

The first run of the same programs (ISO SHA-256
`e14c72cb070d63446d2e263b5a93b9252b9a1bfee5e20d677acb3724c795f706`) passed
sysmon, filer, fontbook and iffview, and failed two ndk checks and one
self-test:

- [timer: line 110 and icon: AmigaDOS error 202](first-ndk-failures.png);
- [hotkeys: Save Settings, AmigaDOS error 202](first-hotkeys-failure.png).

**Timer.** The check gave `UNIT_WAITECLOCK` the relative count meant for
`UNIT_ECLOCK`. WaitEClock reads it as an absolute E-clock time, about 59
minutes after boot. Emulator boots are younger than that; the board had run
two days, so the request completed at once. A fault in the check, fixed in
`stdcheck`.

**Icon.** [`Status` showed Workbench and MiggyDesktop running, and the
failing call was the write at line 102](status-and-icon-line.png). [A probe
then wrote one icon in turn](icon-probe.png): a write right after the
previous write and free failed with 202; the same write 3 s later, and
writes while a copy read from the file was alive, succeeded. Something
watching the drawer opens the `.info` file a moment after each write. The
emulator runs no Workbench and never showed it. `amiga-sys` now tries an
icon write or delete again while the error is 202, for up to two seconds
(`toolchain/OS_DEFECTS.md`, "Races with the running system"). [With that,
the icon and timer checks pass on the board](icon-timer-after-fix.png)
(ISO SHA-256 `e564f12cfe9f54aaecc112c10ceb2552c564535e0cbe206695c89756af920c14`),
and so does hotkeys.

## Standard library unit tests

From an earlier image of the same day (ISO SHA-256
`73875146e48f4b49b7c34f379e33e398af190edeb381547d8d20e9a0228967e0`); the run
was resumed once after the runner stopped, so its settings snapshot was not
compared.

| Run | Time | Result |
|---|---|---|
| `alloc` unit tests | 1529 s | [338 passed, 0 failed](allocunit.png) |
| `alloctests` | 3334 s | [1503 passed, 0 failed](alloctests.png) |
| `coretests` | 7444 s | [2997 passed, 0 failed, 2 ignored](coretests.png) |

`Execute stdunit.script` ran first and finished after 634 s; its result
screen was not kept, so no result is claimed for it here.
