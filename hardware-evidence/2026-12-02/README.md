# Miggy1200 quick-immediate backend qualification, 2026-12-02

Freshly rebuilt Rust executables using LLVM's M68k `ADDQ`/`SUBQ` selection ran on Miggy1200 (68020):

- [`stdcheck`](quick-stdcheck.png): default eight-group suite reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 947,724 bytes; SHA-256 `6b4b5943f9bb82653336e8faf29eae9853c2bcbf19873f42acbb84288d47bd0d`.
- [`threadcheck`](quick-threadcheck.png): `CD0:threadcheck RAM:thread-result.txt` reported `PASS 13 thread checks`; typing result file showed same pass line. Returned to Shell without Guru. Hunk SHA-256 `0648fbcc6af9b750e54a1faa121323decb65af39cd4feab06afc89487de85860`.

Test ISO `NovusQuick-20261202.iso` was uploaded and read back with matching SHA-256 `de1bd4672cb95307c4d32e533838b3a360180237d3a4c55b9d0bd45c9e436306`. CD0 was ejected and test ISO removed from board afterward.

## `BFFFO` leading-zero backend qualification

- Fresh M68020 [`stdcheck`](bfffo-stdcheck.png) includes runtime-sourced zero and nonzero `u32::leading_zeros()` checks. Full eight-group suite reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 935,012 bytes; SHA-256 `cd84b613955aacea3c45dcdb6c665b7227345c8ced99036f9296b22ce4dba8ba`.
- `NovusBFFFO-20261202.iso` upload/readback SHA-256 matched `f917cf5926560dfaae23b619383cb8290b6fd1938c6ba81c56a2d994d1b0aca4`. Test ISO was ejected and removed afterward.

## Small integer zero-count qualification

- Fresh M68020 [`stdcheck`](small-zero-stdcheck.png) includes runtime-sourced zero and nonzero 8-, 16-, and 32-bit leading/trailing zero counts. `CD0:stdcheck one "two words"` reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 935,780 bytes; SHA-256 `5482356a5fe2d3c4b1f64cf692d819243a2daddf13c5d2759a8b5bd2384d48a7`.
- First invocation omitted the fixture's required arguments and reported two expected assertions. The corrected invocation above passed all eight groups.
- `NovusSmallZero-20261202.iso` upload/readback SHA-256 matched `5e9908e787770aa3ca263970743566b5d8fc55e618edc94498c0cacecb7b7b96`. CD0 was ejected and the test ISO removed afterward.

## Cached `timer.device` qualification

- Fresh M68020 [`stdcheck`](eclock-stdcheck.png) calls `Instant::now()` 128 times in succession. `CD0:stdcheck one "two words"` reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 939,476 bytes; SHA-256 `5cbe28c67274efbcd518b3418a78175864f2a866857261626a87d53a84addd13`.
- [`CD0:stdcheck --novus-check time-worker-first`](eclock-worker-first.png) reported `PASS time worker first` and returned to Shell without Guru. Forty successive workers opened and closed their own timer handles before the main thread read the clock. This checks per-task ownership and signal-bit cleanup.
- `NovusThreadClockFinal-20261202.iso` upload/readback SHA-256 matched `59eb6101c56971e94e3e5e3f67e1bab76fa001f01a2ed092a884789bde0b7a32`. CD0 was ejected and the test ISO removed afterward.
- The Hunk is 3,696 bytes larger than the preceding 935,780-byte build. This includes the new clock tests, so it is not an isolated runtime size measurement. Clock-read latency has not yet been measured. The foreign Exec-task fallback has not been tested on a true foreign task.

## Standard library support-status checks

- Fresh M68020 [`stdcheck`](stdlib-status-network.png) returned `PASS network present` on Miggy1200 after checking IPv6 TCP bind/connect and UDP bind produce `Unsupported` errors with an IPv6 message. Its IPv4 TCP, UDP, and DNS checks also passed.
- [`CD0:stdcheck --novus-check time`](stdlib-status-time.png) returned `PASS time`, including `thread::available_parallelism() == 1`.
- [`CD0:stdcheck one "two words"`](stdlib-status-default.png) returned `PASS 8 runtime checks` and a Shell prompt without Guru. Hunk: 942,204 bytes; SHA-256 `3dd1c9c4c01826ae10ff99a1eef5dd85b5a5814e7cd305f15197a3359bb81852`.
- The same Hunk passed FS-UAE 68020 `network`, `network-absent`, and full default smoke runs. ISO upload/readback SHA-256 matched `2ef5561856bf2038ab3697339878c5f780d5ecc68793b01f16b56efc8d5fc0bf`; CD0 was ejected and the test ISO removed afterward.
- A Rustdoc-only update changed the rebuilt Hunk, so it was tested again: [`network`](stdlib-docstatus-network.png) returned `PASS network present`, and the [full suite](stdlib-docstatus-default.png) returned `PASS 8 runtime checks` and a Shell prompt without Guru. Hunk: 942,084 bytes; SHA-256 `746d873f5257dad718ee14814560ebaa0da8e96d2e1862a29b28a9d180553114`. FS-UAE 68020 `network`, `network-absent`, and full default runs also passed. ISO upload/readback SHA-256 matched `da30ac318ac84925773d170da46e4ff7fb71566f092442a949f64144e586e936`; CD0 was ejected and the test ISO removed.

## `WaitSelect` descriptor sizing

- Fresh M68020 `stdcheck` with a dynamically sized bitset for TCP `connect_timeout` returned [`PASS network present`](stdlib-select-network.png) and [`PASS 8 runtime checks`](stdlib-select-default.png) on Miggy1200; both returned to Shell without Guru.
- Same Hunk passed FS-UAE 68020 `network`, `network-absent`, and full default checks. Hunk: 942,588 bytes; SHA-256 `fabc5d10a2537df5b18493e122b3b75c833f179e30f2bfa21ede30989c885f82`. ISO upload/readback SHA-256 matched `f82dac3ced52d1d01fae6eb9854e70874dd5522d72985d0e3b08032fc3e5e7ea`; CD0 was ejected and test ISO removed.
- Hunk grew 504 bytes from preceding build. Current stacks did not yield a socket descriptor above 255, so larger-set branch remains unverified on a live stack.

## Process-wide Rust TLS

- Final 68020 [`stdcheck`](stdlib-tls-stdcheck.png) reported `PASS 8 runtime checks` and returned to Shell without Guru. [`--novus-network-check`](stdlib-tls-network.png) reported `PASS network present` and returned. Hunk: 945,076 bytes; SHA-256 `c39167797b87ead0cd6fb071c5b561fb5a2576a38f4fd2dbb3e362708f165a34`.
- Fresh upstream [`std` unit Hunk](stdlib-tls-linked-copies.png) ran `linked_std_copies_destroy_both_thread_locals`: 1 passed, 0 failed, both linked `std` copies' thread-local destructors ran, and Shell prompt returned without Guru. Hunk: 1,819,740 bytes; SHA-256 `b15a577bce102ea011db79919e3dd4cae6d70c90b4110f9d6d188f7ca1ed40ff`.
- Same unit Hunk passed that regression, 21 time-related tests, and 37 TCP tests on FS-UAE 68020. Final `stdcheck` passed its full eight-group FS-UAE 68020 run. ISO upload/readback SHA-256 matched `c1b01f8923c90f7ac9f4bbc050498d5373cb3602cb9b71690db1d78ed2ec8284`; CD0 was ejected and test ISO removed.
- A later rustdoc status marker for unsupported subsecond `TcpStream::set_linger` rebuilt `stdcheck` with unchanged size but new SHA-256 `13b7ee6196ff0012b7ab7c8522047b55f6123e8b8e61f42dfbf2a371f1156693`. Its [full eight-group suite](stdlib-linger-rustdoc-stdcheck.png) passed FS-UAE 68020 and Miggy1200, returning to Shell without Guru. ISO upload/readback SHA-256 matched `211127b568dfea1828d5db97a67ceadf627a73cde32c1e6ac6a8c270c813f17d`; CD0 was ejected and test ISO removed.

## Foreign DOS process clock

- Fresh M68020 `stdcheck` has a DOS `NP_Entry` child read `Instant::now()` 17 times without Rust startup or TLS ownership. Its [`NP_ExitCode` probe](foreign-instant-np-exit.png) reported `PASS NP_ExitCode` and returned to Shell on Miggy1200. Same focused probe passed FS-UAE 68020.
- Same Hunk's [full eight-group suite](foreign-instant-stdcheck.png) reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 945,236 bytes; SHA-256 `e218a97175de85420090885f05d205a470b68ed371674eb2731761adf810481e`. ISO upload/readback SHA-256 matched `df04df03f0c5198f31d4961551d523bd9d0ec3cd94a5df18c7167454fcb33856`; CD0 was ejected and test ISO removed.
- A subsequent rustdoc marker for `Dir::rename` rebuilt `stdcheck`. Final Hunk: 945,132 bytes; SHA-256 `7c47e490d587229944105661b59bed7fb19ef887a5201dc3d6f54c607536de1a`. Focused foreign-process probe and full eight-group suite passed FS-UAE 68020; both also passed [Miggy1200](foreign-instant-doc-np-exit.png) ([full suite](foreign-instant-doc-stdcheck.png)). Both hardware runs returned to Shell without Guru. ISO upload/readback SHA-256 matched `1bb03734b9835ca1d7ff5e83affc8f77d7fe384444ddd97d3914fc6cc0ac7b6f`; CD0 was ejected and test ISO removed.

## Lock-backed directory handles

- Previous `std::fs::Dir::open` accepted a regular file on FS-UAE 68020. Native lock-backed backend rejects it with `NotADirectory`; the expanded `stdcheck` probe covers clone lifetime, scoped relative operations, worker use, and current-directory restoration after failure.
- Fresh [`stdcheck`](dirfd-stdcheck.png) passed all eight runtime groups on Miggy1200 and returned to Shell without Guru. Matching CPU-selected full suites passed FS-UAE 68020/30/40/60. Hunk on Miggy1200: 959,132 bytes; SHA-256 `f39efa864babf44903791a54828aeed678fb678f3178242df530e1a48eca587d`. ISO upload/readback SHA-256 matched `4e1818d1a1ca996933dfd234548f639e9503d790382025bd1b49b18b01714f9d`; CD0 was ejected and test ISO removed.
- Final [`stdcheck`](dirfd-final-stdcheck.png) also rejects unsupported directory write mode and marks it in rustdoc. It reported `PASS 8 runtime checks` on Miggy1200 and returned to Shell without Guru. The same CPU-selected full suite passed matching FS-UAE 68020/30/40/60; M68080 linked without Apollo runtime test. M68020 Hunk: 959,772 bytes; SHA-256 `402f3944943990acff280b9d2b78aa0368ee56b46994ac4d426967d4385f690c`. ISO upload/readback SHA-256 matched `ccd228a27275af64820e1c26f610e0cbb817a0ef212ddaeb5db9932e4eb7f60c`; CD0 was ejected and test ISO removed. An initial hardware attempt ran a truncated command after keyboard RPC timeout and failed only its argument assertion; the complete command then passed.
