# Miggy1200 Rust stdlib qualification, 2026-11-30

## Runtime `strlen` and upstream `coretests` build

- Upstream `coretests` build exposed missing `strlen` for dynamic `CStr::from_ptr`. `amiga-link` now provides it; `stdcheck` exercises runtime C string length. Final 641,504-byte Hunk, mode `0755`, SHA-256 `80733d5bdc2fd043437f14a36ee49271d98125d92a6545d65faf50cc764c9c50`, passed full eight-group suite in FS-UAE 68020 and [Miggy1200](strlen-miggy.png). Board returned to Shell without Guru. `NovusStrlen-20261130.iso` upload readback SHA-256 `812ee9338ff99fe892a4ace409a0a9ecbf967256aa979b2cc962ebea9496ad2d`; ISO ejected.
- Upstream `coretests` now compiles and links in debug and release for the Amiga target using `compiler-builtins-mem`. The 3.7 MiB release Hunk did not finish `--list` within 180 seconds in disposable FS-UAE 68020. Test execution and cause of timeout remain unqualified; emulator was stopped.

## Custom Waker and async cancellation

- `stdcheck` now checks `Arc<Wake>` delivery via `wake_by_ref`, cloned Waker `wake`, and drop of a pending async future with a captured guard. Full eight-group suite passed FS-UAE 68020/30/40/60 profiles and [Miggy1200](custom-waker-miggy.png); board returned to Shell without Guru.
- Final 640,980-byte Hunk, mode `0755`, SHA-256 `3a9834490478e94b6bf9059892d8a3f9587e40f0ab63c0ccb9dec9411185fb52`. `NovusWaker-20261130.iso` upload readback SHA-256 `3af45a34ca8b5050ec9c19137e9346205092a5fe4ff588142c830b9fd6802bda`; ISO ejected. Executor scheduling and broader cancellation remain unqualified.

## Future and task polling

- `stdcheck` now checks `std::future::poll_fn` transitions from `Pending` to `Ready` through `std::task::Context` and `Waker::noop`, then polls an `async` block awaiting `future::ready`. Full eight-group suite passed FS-UAE 68020/30/40/60 profiles and [Miggy1200](future-task-miggy.png); board returned to Shell without Guru.
- Final 639,292-byte Hunk, mode `0755`, SHA-256 `6bb0d3af5cf7e31636c1eb1f9ad55b8a3b687a37506dc7ae1ee054dbfa948385`. `NovusFuture-20261130.iso` upload readback SHA-256 `40c9c405d502e1add0ebe41a168c3930748f5bdc78b1ffa20be8384a258b0d4b`; ISO ejected. Custom Wakers and executors remain unqualified.

## Portable SIMD first target probe

- `stdcheck --novus-check simd` exercises runtime-sourced four-lane `u32` add, comparison mask, selection, and four-lane `f32` multiply through unstable `std::simd`. The focused probe passed FS-UAE 68020/30/40/60 profiles and [Miggy1200](simd-focused-miggy.png). Full eight-group `stdcheck` passed FS-UAE 68020 and [Miggy1200](simd-default-miggy.png), returning to Shell without Guru.
- Final 639,292-byte Hunk, mode `0755`, SHA-256 `7eb2f5d49a7d674ba6c2f8b8d0ba082fda95b6a3fd2450ccb08929dc8d1a5e29`. `NovusSimd-20261130.iso` upload readback SHA-256 `ba2725eea91de231cc932ce7d8fc57401e87ec00e2d6e0edaedfe4625da175e6`; ISO ejected. This proves functional behavior of the selected operations, not vector instruction use or SIMD performance.

## Live Rust backtrace

- `Backtrace::force_capture()` previously returned `Unsupported` because AmigaOS selected the no-op backend. It now uses the crash reporter's bounded call-site scanner against the current task stack. Amiga `Display` and `Debug` show raw addresses plus Hunk offsets. This direct formatter saved 37,444 bytes compared with the generic backtrace formatter in the same probe.
- Final 638,012-byte Hunk, mode `0755`, SHA-256 `7079965ae42893fb9deadea4b88931c102b501a119c619ad5d54f6185d6f01fe`, passed focused `stdcheck --novus-check backtrace` on FS-UAE 68020/30/40/60 profiles and full eight-group `stdcheck` on 68020. Focused probe captures on both main task and spawned Rust worker, then formats worker trace on parent. Miggy1200 passed final focused [backtrace](backtrace-focused-miggy.png) and [full suite](backtrace-default-miggy.png), returning to Shell without Guru. Final `NovusBacktrace-20261130.iso` upload readback SHA-256 `ecae779e4b255bc21be07f9ed9c071d9957e95bbec8fa5f14ca17eaab76b0c52`; ISO ejected. This is a best-effort trace: Hunk has no unwind tables, so the scan may miss frames or include false positives.

## Socket errors after TCP shutdown

- A public `TcpStream` regression closes its write half, then checks that the next write returns `BrokenPipe`. FS-UAE failed before the backend fix with `bsdsocket error 32 (Other)`. NDK Roadshow `errno.h` defines 32 as EPIPE and 58 as ESHUTDOWN; both now map to `BrokenPipe`. The same table now distinguishes ENETDOWN (50), ENETUNREACH (51), ENETRESET (52), and EHOSTDOWN/EHOSTUNREACH (64/65).
- Rebuilt packaged Rust toolchain. Final 631,616-byte Hunk, mode `0755`, SHA-256 `0794e8b306a146cd132335e560abc6113e8e1c2f2d513d6559964baa69721312`, passed focused network and full default checks on FS-UAE 68020/30/40/60, plus 68080-selected compatibility under 68060. All five builds were byte-identical. Miggy1200 passed focused [`CD0:stdcheck --novus-network-check`](socket-error-focused-miggy.png) and full [`CD0:stdcheck one "two words"`](socket-error-default-miggy.png), returning to Shell without Guru. `NovusSocketError-20261130.iso` upload readback SHA-256 `56369217a74cb822a823c921fd18627a5b829ea6325a07f8e585af9586df7fa8`; ISO ejected. ENETDOWN/ENETUNREACH/ENETRESET/EHOST* branches follow NDK constants but lack native fault injection.

## TCP vectored I/O with empty first buffer

- Amiga `TcpStream::read_vectored` and `write_vectored` previously used the first slice even when empty. The new network regression sent `ping` with an empty first write slice and failed in FS-UAE before the fix. Both methods now use Rust's shared default vectored helpers, matching the Amiga file and pipe backends. The regression also reads `more` into an empty first read slice plus a nonempty second slice.
- Rebuilt packaged Rust toolchain. Final 629,532-byte Hunk, mode `0755`, SHA-256 `36fc82c810b035eb7d3b215a07e3ef5982b2d02f8c34f3ffb6b4250f4e039c11`, passed focused network and full default checks on FS-UAE 68020/30/40/60, plus 68080-selected compatibility under 68060. All five builds were byte-identical. Miggy1200 passed focused [`CD0:stdcheck --novus-network-check`](tcp-vectored-focused-miggy.png) and full [`CD0:stdcheck one "two words"`](tcp-vectored-default-miggy.png), returning to Shell without Guru. `NovusTcpVectored-20261130.iso` upload readback SHA-256 `3b0362c027c128df6fa12dca259f593b86b2d66596c752623a2632bb357df158`; ISO ejected.

## TCP peek and connected UDP coverage

- `stdcheck --novus-network-check` now verifies that TCP `peek` leaves bytes for `read_exact`, then connects a UDP socket and checks `peer_addr`, `send`, and `recv` against loopback. Focused network and full default checks passed FS-UAE 68020/30/40/60; the 68080-selected binary passed both under 68060 compatibility.
- All five CPU-selected Hunks are byte-identical: 628,680 bytes, mode `0755`, SHA-256 `4c293d2911b1e5ea19a6063333ebf4290ec18594ae4005d6049de921d0c08e93`. `NovusNetworkCoverageFinal-20261130.iso` upload readback SHA-256 `6fdc656d3b31f912b562ad6df4e84d518f8e4a47dbab25e158b10bdc269a5317`. Miggy1200 passed focused [`CD0:stdcheck --novus-network-check`](network-coverage-miggy.png) and full [`CD0:stdcheck one "two words"`](network-coverage-default-miggy.png), returning to Shell without Guru. ISO ejected. Other socket options, alternate stacks, long-running stress, and native 68030+ CPUs remain unqualified.

## `Command` argument error

- `Command::arg` rejects control characters before launching child. The `InvalidInput` error now says `AmigaDOS command argument contains a control character`; `stdcheck` asserts both kind and message.
- Rebuilt packaged Rust toolchain after changing forked `std`. Final 620,928-byte Hunk, mode `0755`, SHA-256 `18eb023ee3470b4abd1ff05bb5d5722fe86db35d051abb69c0d8748b0dba6249`, passed focused command check and all eight default groups in FS-UAE 68020.
- `NovusArgsError-20261129.iso` upload readback SHA-256 `456d421c46f9a176cf3b09c3590d52dea815ba1650b408c2f4b80beaca583a8a`. Miggy1200 passed focused [`CD0:stdcheck --novus-command-check`](args-error-command-miggy.png) and full [`CD0:stdcheck one "two words"`](args-error-default-miggy.png), returning to Shell without Guru. ISO ejected.
- Five CPU-selected Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. CPU-specific tuning and native 68030/40/60/80 runs remain unqualified.
- Saved `68020.fs-uae`, `68030.fs-uae`, `68040.fs-uae`, and `68060.fs-uae` CPU profiles under `toolchain/smoke/fsuae-profiles`. Harness now loads each profile and supplies disposable storage and Kickstart paths. Re-ran the current Hunk: full suite passed all four matching profiles; 68080-selected Hunk passed the 68060 profile.

## AmigaDOS environment variable name guard

- NDK SetVar documentation says names containing `//` crash on releases before V47. One shared `native_var_name` check now guards Rust `getenv`, `setenv`, `unsetenv`, and child `Command::env` against empty names, `=`, and `//`. Invalid child names return `InvalidInput` before launch. A deliberate public `env::set_var` panic was removed from the default test because this target aborts on panic; FS-UAE printed the specific error and did not complete the suite.
- Rebuilt packaged Rust toolchain. Final 624,936-byte Hunk, mode `0755`, SHA-256 `b7f2264e76e05e49cddb27016c8a83cda21b65157d7fdd4c44831cdac095c439`, passed focused command and full eight-group FS-UAE 68020 checks. Miggy1200 passed focused [`CD0:stdcheck --novus-command-check`](env-name-command-miggy.png) and full [`CD0:stdcheck one "two words"`](env-name-default-miggy.png), returning to Shell without Guru. `NovusEnvNameGuard-20261130.iso` upload readback SHA-256 `8a09512c77f6dd984bb84ecab7fa10d885f8a7445bf07b13547a5afd91d455f4`; ISO ejected.
- Five CPU-selected Hunks have identical bytes and SHA-256. Full eight-group runs passed the checked-in FS-UAE 68020/30/40/60 profiles; the 68080-selected Hunk passed the 68060 profile as a compatibility check. Native 68030/40/60/80 runs and CPU-specific tuning remain unqualified.

## DOS environment values above 64 KiB

- `stdcheck` writes 300-byte and 70,000-byte local variables directly through DOS `SetVar`, bypassing Rust's change cache. Before the runtime fix, FS-UAE reported `FAIL env: environment variable not found` for the larger value. Rust `GetVar` now sizes from DOS-reported full length with no 64 KiB cap. It also handles V36's distinct return-length rule without slicing past the buffer.
- Rebuilt packaged Rust toolchain. Final 621,652-byte Hunk, mode `0755`, SHA-256 `ac84d7684850ce31fac2678791d546472abfaa44ffc4f3d399b71253f08e542c`, passed all eight groups in FS-UAE 68020 and [on Miggy1200](env-70k-miggy.png). Board returned to Shell without Guru. `NovusEnv70K-20261130.iso` upload readback SHA-256 `f1786b45f33e2ae5c01f866d8a278a02989c1158408eaee6c63a7cfde646f2be`; ISO ejected.
- Five CPU-selected Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. The V36 `GetVar` sizing branch was checked against the NDK contract but not exercised on a V36 OS. CPU-specific tuning and native 68030/40/60/80 runs remain unqualified.

## Large child-local `Command::env`

- `stdcheck` now launches a child with a 70,000-byte `Command::env` value. Child checks the full value through `env::var` and `vars_os`; parent checks its environment was unchanged. Focused command and default eight-group checks passed FS-UAE 68020.
- Final 623,188-byte Hunk, mode `0755`, SHA-256 `bc5806a6981c3ce3488b828cbb224dabe9a88661cf053ab846290338dc4663d6`, passed focused [`CD0:stdcheck --novus-command-check`](child-env-70k-command-miggy.png) and full [`CD0:stdcheck one "two words"`](child-env-70k-default-miggy.png) on Miggy1200. Both returned to Shell without Guru. `NovusChildEnv70K-20261130.iso` upload readback SHA-256 `cbe8029994cabb1ee5db0087c2566a320d1c05facf686d0b431ee2e44ad7d501`; ISO ejected.
- Five CPU-selected Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. CPU-specific tuning and native 68030/40/60/80 runs remain unqualified.
