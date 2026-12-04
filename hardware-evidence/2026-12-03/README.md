# Runtime hardware query, 2026-12-03

## Native memory builtins

Fresh M68020 `stdcheck` with 68k `memcpy`, `memmove`, and `memset`: 991,580
bytes, SHA-256 `b6c1996cffabf047285925c8cc8a52988027d5c4c8ebbeaff4638e2a741f3af6`.
The Rock Ridge/Joliet ISO upload and readback matched SHA-256
`d2e769d43c631627dcc76d94a07e9845eece6ebb76018e266a2b9f702e7fffc8`.
[`CD0:stdcheck one "two words"`](stdlib-memory-builtins.png) passed all eight
runtime groups on Miggy1200 and returned to Shell without Guru. The same Hunk
passed on FS-UAE 68020; separately selected M68060 passed FS-UAE 68060. After
the run, CD0 was ejected, the ISO deleted, and board settings matched the
pretest RPC snapshot. Changing the symbols from global to weak linkage left
the qualified M68020 Hunk byte-identical.

Fresh M68020 `stdcheck` Hunk: 963,716 bytes; SHA-256
`e0f1e5ce796074ffb6a59eb311a71eebe697f5f3be200d46bc78f8fa233d4250`.
The test ISO's upload and readback matched SHA-256
`4d0c86b960d170610a9c440811f1229a8cf4c1e8a3bb4d7484be29e6f5181776`.

- [`--novus-check memory`](hardware-memory.png) reported CPU class M68020,
  no FPU, AGA native chipset, registered RTG modes, and `PASS memory`. It
  checked available chip RAM and the largest free chip block before allocating
  chip memory and a separate aligned block. Shell prompt returned without Guru.
- [Full eight-group suite](hardware-full.png) reported `PASS 8 runtime checks`
  and returned to Shell without Guru.
- The same Hunk passed focused memory checks on FS-UAE 68020/30/40/60.
  Exec reported M68020/None, M68030/None, M68040/Integrated, and M68040/None
  respectively. The 68060 emulator profile thus underreported CPU class to
  Exec. All four reported ECS from graphics.library revision bits `0x13` and
  no registered RTG modes. The full eight-group suite also passed FS-UAE 68020.

Miggy1200 reported AGA and registered non-native display modes. This checks
the positive RTG mode-database path on that system; it does not prove every
RTG driver registers modes identically or identify the display card model.
Exec attention flags do not distinguish Apollo 68080 from a compatible 68060.

CD0 was empty before the test. Afterward it was ejected and the temporary ISO
was deleted. Settings values, ROM paths, empty CD0/DF0, and existing DF1
`NovusQueue-20261119.adf` matched the pretest snapshot.

## Upstream pipe subprocess on Miggy1200

Fresh upstream `pipe_subprocess` Hunk linked against current target `std`:
592,468 bytes; SHA-256
`69c7cf09de8bef28dcca8910e42d3a1a612417be3058d7b4fafa5b06fb69f8ad`.
The test ISO passed upload/readback SHA-256 verification
(`0850bce689261df31f3f22f029b63bcade65fc9fd70314f31253ae49a61dfdef`).
[`CD0:pipetest`](upstream-std-pipe-subprocess.png) passed 1/1 on Miggy1200 in
0.55 seconds, using the board's existing `PIPE:` service. The same Hunk passed
1/1 on FS-UAE 68020 in 0.28 seconds with Queue-Handler mounted. Shell
returned without Guru. CD0 was ejected, the test ISO deleted, and settings
values, revision, ROM paths, empty CD0/DF0, and existing DF1 matched the
pretest snapshot.

## Upstream synchronization and thread-local tests on Miggy1200

Fresh upstream `sync` Hunk linked against current target `std`: 1,472,048
bytes; SHA-256
`9594268b161227eafaf67ad90499bf433fad264148673312c17ea8ed483a09e7`.
The test ISO passed upload/readback SHA-256 verification
(`7f066f2ef772bf84f69cacc34b14214c01132b9e7df388752c28d2c33dac7b7f`).
[`CD0:synctest --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic`](upstream-std-sync.png)
passed 287, failed 0, ignored 44, and filtered 3 panic cases in 393.87
seconds. The same Hunk passed 287/0/44 with 3 filtered on FS-UAE 68020 in
371.31 seconds. Ignored cases include panic-unwind dependent tests and an
upstream reader-limit stress test requiring `u32::MAX` iterations.

Fresh upstream `thread_local` Hunk: 646,452 bytes; SHA-256
`bb2c7915c3e576bad9793bfa4a4e4851981ccfb4c4b27d30843676c3150b6830`.
The test ISO passed upload/readback SHA-256 verification
(`30cd683620fb419e2a8280e6881ca06dcff5a0c5c32868019bd42bbe993b8146`).
[`CD0:threadtest --test-threads=1 --no-capture`](upstream-std-thread-local.png)
passed 12/12 on Miggy1200 in 3.95 seconds. The same Hunk passed 12/12 on
FS-UAE 68020 in 3.11 seconds. Both hardware runs returned to Shell without
Guru. Both ISOs were ejected and deleted; settings values, revision, ROM
paths, empty CD0/DF0, and existing DF1 matched the pretest snapshot.

## Upstream time and path tests on Miggy1200

Fresh upstream `time` Hunk linked against current target `std`: 614,280
bytes; SHA-256
`73a7f3acfab3fb0b0361b7939291cb3edcfe922819bfc46c08e28846ede35584`.
The final test ISO passed upload/readback SHA-256 verification
(`339f9414cb3ef48c85a16083fc71d57b141f8f0c10ec9e1ee23dd5a27f49bb36`).
[`CD0:timetest --test-threads=1 --no-capture`](upstream-std-time.png)
passed 14/14 on Miggy1200 in 5.79 seconds. The same Hunk passed 14/14 on
FS-UAE 68020 in 4.43 seconds. An initial ISO omitted Rock Ridge naming, so
AmigaDOS could not find `CD0:timetest`; rebuilding the ISO with Rock Ridge
fixed the test media. This was an ISO layout error, not a Hunk failure.

Fresh upstream `path` Hunk: 746,348 bytes; SHA-256
`8ae3bff8bbbc8d5cf5225f2073563a26559931711bb638c32b429ff5753ea1e6`.
The test ISO passed upload/readback SHA-256 verification
(`502e25c8565cb43de106133cd783407a8455424d0e93cbce49bb35bb730e8546`).
[`CD0:pathtest --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic`](upstream-std-path.png)
passed 31, failed 0, ignored 0, and filtered 1 panic case on Miggy1200 in
2.48 seconds. The same Hunk passed 31/0/0 with 1 filtered on FS-UAE 68020
in 1.18 seconds. Both hardware runs returned to Shell without Guru. Both
ISOs were ejected and deleted; settings values, revision, ROM paths, empty
CD0/DF0, and existing DF1 matched the pretest snapshot.

## Upstream environment, thread, and process tests on Miggy1200

Four fresh upstream integration Hunks linked against current target `std`
were packed into one Rock Ridge/Joliet ISO. Upload and readback matched
SHA-256 `0d78ebf724fa03c33e3e0174d1d8f93e7d1a35df8b5f7b151c22577ff6f46569`.

| Hunk | Bytes | SHA-256 | Miggy1200 result | FS-UAE 68020 result |
| --- | ---: | --- | --- | --- |
| [`envtest`](upstream-std-env.png) | 604,520 | `53636ead88cb9d5993b262205a7b8ff1873bf338ee9a3331928bad8ff1073df6` | 6 passed, 0 failed; 14.21 s | 6 passed, 0 failed; 0.34 s |
| [`envmod`](upstream-std-env-modify.png) | 613,412 | `3cc02b5642f0256d626549116552d1ca4536a50de1b6571217715f912b243049` | 7 passed, 0 failed, 1 platform ignore; 3.03 s | 7 passed, 0 failed, 1 ignored; 0.83 s |
| [`threadtest`](upstream-std-thread-integration.png) | 594,932 | `949e977d095de060d702b0b54f01708091f5c17d038a97802176e06a87ebb9d5` | 5 passed, 0 failed; 0.66 s | 5 passed, 0 failed; 0.42 s |
| [`processtest`](upstream-std-process-spawning.png) | 611,100 | `87e66874b981d4a05177d609e948c0c6c846edb50fbb464bd50bf3dc9d784437` | 1 passed, 0 failed; 3.15 s | 1 passed, 0 failed; 1.94 s |

Each Miggy1200 run used `--test-threads=1 --no-capture` and returned to Shell
without Guru. `process_spawning::issue_15149` copied its Hunk into a temporary
directory, launched it by bare name using both explicit and inherited `PATH`,
and checked the child output. Environment writes used process-local variables.
The ISO was ejected and deleted; settings values, revision, ROM paths, empty
CD0/DF0, and existing DF1 matched the pretest snapshot.

## Upstream numeric and error tests on Miggy1200

Two fresh upstream integration Hunks linked against current target `std`
were packed into one Rock Ridge/Joliet ISO. Upload and readback matched
SHA-256 `88879c800fa583050d71a432c91bee7e67ddbde4d651ce48ce46d882004280ce`.

| Hunk | Bytes | SHA-256 | Miggy1200 result | FS-UAE 68020 result |
| --- | ---: | --- | --- | --- |
| [`errortest`](upstream-std-error.png) | 624,820 | `afc3204d21a70483c7b3dd520d9ffd6a28273993ef4013e3f08ad31c7105ff58` | 14 passed, 0 failed; 2.16 s | 14 passed, 0 failed; 0.64 s |
| [`numtest`](upstream-std-num.png) | 599,456 | `caf5bc86bb55e4de9459248c063ec15fbf62bb95c3005461f71977b360191be0` | 25 passed, 0 failed; 1.73 s | 25 passed, 0 failed; 0.78 s |

Each Miggy1200 run used `--test-threads=1 --no-capture` and returned to Shell
without Guru. `error` includes report formatting with captured backtraces;
`num` checks arithmetic, powers, saturation, and integer conversion. The ISO
was ejected and deleted. Settings values, revision, ROM paths, empty CD0/DF0,
and existing DF1 matched the pretest snapshot.

## Upstream panic trait test on Miggy1200

The Rust distribution was rebuilt from the current fork before compiling this
integration Hunk: its installed `rust-src` previously lagged five current `std`
source files. A fresh Cargo target directory forced `-Z build-std` to compile
the updated sources. The resulting `panic` Hunk is 699,164 bytes, SHA-256
`1ceb7f2840b9310ce9e15d1910ba46b57cfcc61818ab29f05de040d6a5019834`.
The Rock Ridge/Joliet ISO passed upload/readback SHA-256 verification
(`8e56f966c4bc009f47db4c6ca1bb170af189fc777099e80486905c049a6aadc1`).
[`CD0:paniccheck --test-threads=1 --no-capture`](upstream-std-panic.png)
passed the upstream `panic_safety_traits` case (1 passed, 0 failed) in 0.13
seconds and returned to Shell without Guru. The same Hunk passed 1/1 on
FS-UAE 68020 in 0.06 seconds. This test checks `UnwindSafe` trait
bounds; it does not exercise panic unwinding. The ISO was ejected and deleted,
and board settings matched the pretest snapshot.

## Upstream string and SyncView tests on Miggy1200

Two fresh integration Hunks built against the rebuilt Rust distribution were
packed into one Rock Ridge/Joliet ISO. Upload/readback matched SHA-256
`3b3b70954370e9b651163decaa18a20d63c6deac5be463d9394042dd1eeea221`.

| Hunk | Bytes | SHA-256 | Miggy1200 | FS-UAE 68020 |
| --- | ---: | --- | --- | --- |
| [`istr`](upstream-std-istr.png) | 702,976 | `c7a4248cef2fda40d80bbb57d15c234801a831960725839fe6e519b970319768` | 5 passed, 0 failed; 0.47 s | 5 passed, 0 failed; 0.23 s |
| [`syncview`](upstream-std-syncview.png) | 700,280 | `22ee16153cb58bbfb86870a26f8377478b1e6c27b0bdf72333f68e9398ba14e1` | 4 passed, 0 failed; 0.33 s | 4 passed, 0 failed; 0.15 s |

Both board runs used `--test-threads=1 --no-capture` and returned to Shell
without Guru. `SyncView` includes pinned projection and async forwarding. The
ISO was ejected and deleted; settings, ROM paths, empty CD0/DF0, and existing
DF1 matched the pretest snapshot.

## Upstream bare directory creation on Miggy1200

Fresh `create_dir_all_bare` integration Hunk: 709,528 bytes; SHA-256
`e3e240cf3dfb445508a9e6e2c313e0d8c2b56d592988499c22796a20901b16ee`.
Its Rock Ridge/Joliet ISO passed upload/readback SHA-256 verification
(`b06b7113f10a705fb7d5732e9c2c3eecc7efa0b193338ac605799985cfeca1f9`).
[`CD0:createbare --test-threads=1 --no-capture`](upstream-std-create-dir-bare.png)
passed 1/1 in 0.26 seconds and returned to Shell without Guru. The same Hunk
passed 1/1 on FS-UAE 68020 in 0.22 seconds. The test changes current directory,
creates a bare relative path, then restores current directory. The ISO was
ejected and deleted; board settings matched the pretest snapshot.

## Upstream alloc and std tests on Miggy1200

Fresh `alloctests` Hunk: 1,696,912 bytes; SHA-256
`806b40510c06e5459ed90310135eae4ca3d724154aa03fad762230db426fee2f`.
The combined test ISO passed upload/readback SHA-256 verification
(`bbfbf6aac5f59f04238f2bc61c124fd853c31dd96f6fb12662ab996f54e1aa02`).
[`collections::btree::map::tests`](upstream-alloc-btree-bfextu.png) passed 117,
failed 0, ignored 14, filtered 207 in 626.29 seconds, including two
one-million-iteration stress tests. Shell returned without Guru.
The same Hunk's full upstream `alloc` unit suite ran with
`CD0:ALLOCTST -Z unstable-options --test-threads=1 --exclude-should-panic`.
[Final screen](upstream-alloc-unit-full.png) shows 289 passed, 0 failed,
21 ignored, and 28 panic-abort cases filtered; Shell returned without Guru.
Screenshot SHA-256 is
`4fcb50a5b936147ae0dc31ed762dc3f04d804a97a20f5f5e47cef085f29371d0`.
The ISO upload/readback again matched the SHA-256 above. CD0 was empty before
and after; the temporary ISO was ejected and deleted. Settings values,
revision, ROM paths, empty DF0, and existing DF1 matched pretest state.

Upstream `fs::tests::recursive_mkdir_dot` first exposed an AmigaDOS path bug:
`create_dir_all(".")` tried `CreateDir("")`, which returned error 218 on
Miggy1200. [Before](upstream-std-fs-dot-before.png) and
[after](upstream-std-fs-dot-fixed.png) show the exact test failing and then
passing after `DirBuilder::mkdir` checks the existing current directory.
Fresh fixed `stdunit` Hunk: 1,827,408 bytes; SHA-256
`8dac54721b61ea83d163b6a440460717239e4d80027c8382a0bd42360d8be12b`.
With that Hunk, [`fs::tests`](upstream-std-fs-fixed.png) passed 107, failed 0,
ignored 1, filtered 273 in 152.82 seconds. The same Hunk's
[`thread::tests`](upstream-std-thread-fixed.png) passed 26, failed 0, ignored 5,
filtered 350 in 5.28 seconds. Each run returned to Shell without Guru.

Miggy1200's lwIP socket stack accepts a bind to nonlocal `1.1.1.1` and can
report `ConnectionAborted` for a connect to `0.0.0.0:1`. These valid stack
outcomes differed from upstream test assumptions. The
[original `connect_error` run](upstream-std-tcp-connect-before.png) failed its
assertion and returned to Shell without Guru. The updated tests accept these
outcomes while checking the bound address and error kind. Fresh network
`stdunit` Hunk: 1,828,344 bytes; SHA-256
`56c6e554010a34270a0de3334b63c5955b092a716093c830070b7e713d4307f2`.
Its test ISO passed upload/readback SHA-256 verification
(`2f8a1bf92a4dd4748560a716134c856dc6d53f63d85f633a608ebb1cee590416`).
[`bind_error`](upstream-std-bind-fixed.png) passed both TCP and UDP cases;
[`connect_error`](upstream-std-connect-fixed.png) passed its TCP case. Both
returned to Shell without Guru.

Broader TCP and UDP runs exposed a socket default and an unsupported option in
that lwIP stack.
[`TCP_NODELAY`](upstream-std-tcp-nodelay-before.png) was enabled immediately
after connecting, while the upstream test assumed it started disabled. Both
[`TCP TTL`](upstream-std-tcp-ttl-before.png) and
[`UDP TTL`](upstream-std-udp-ttl-before.png) setters returned BSD error 42
(`ENOPROTOOPT`). The Amiga backend maps BSD errors 42 and 45 to `Unsupported`.
Upstream target tests check
`TCP_NODELAY` transitions regardless of initial state and accept `Unsupported`
for TTL on stacks that lack the option.

Verification `stdunit` Hunk: 1,828,788 bytes; SHA-256
`2601cdf5caebd5789b3b3635730cafd36305841992ade36fc47ed36b20c69bc5`.
`NovusStdNetVerify-20261202.iso` passed upload/readback SHA-256 verification
(`42969e0559f545e37c1c0e75de3710713533c97ddbdba7175363f7a047126558`).
[`nodelay`](upstream-std-nodelay-fixed.png) passed its enable/disable
transitions, [`net::tcp::tests`](upstream-std-tcp-fixed.png) passed 37/37 in
36.39 seconds, and [`net::udp::tests`](upstream-std-udp-fixed.png) passed 15/15
in 3.93 seconds. Each run returned to Shell without Guru. A preceding Hunk
with the same backend changes passed TCP 37/37 and UDP 15/15 on FS-UAE 68020;
the final Hunk's focused `nodelay` case passed there too.
The [full upstream `stdunit` run](upstream-std-full.png) on Miggy1200 passed
358, failed 0, ignored 12, and filtered 11 `should_panic` tests in 274.43
seconds. Shell returned without Guru. The same Hunk passed 358/0/12 with 11
filtered in one FS-UAE 68020 boot (316.47 seconds). Ignored tests require
panic unwinding or are upstream's 1,000-second filesystem race test.

Final source removes a redundant socket-option readback. Its `stdunit` Hunk is
1,828,460 bytes; SHA-256
`f1641892162b43b072fd6329bb0294f49a1e48fdf147bd96eecbaca73773d585`.
The final test ISO passed upload/readback SHA-256 verification
(`e967a642c5732f3c42144cda0faa75b371eb6774e49cbefe97950f72b92da970`).
[`net::tcp::tests::nodelay`](upstream-std-nodelay-final.png) passed 1/1 on
Miggy1200 in 0.22 seconds and also passed 1/1 on FS-UAE 68020. Shell returned
without Guru.

The same final Hunk's
[`abort_worker_uses_owning_runtime`](upstream-std-abort-worker.png) passed
1/1 on Miggy1200 in 1.54 seconds and on FS-UAE 68020 in 0.80 seconds. It
spawns itself as a child, aborts a worker owned by one linked `std` copy after
another linked copy registers its exit handler, and expects process exit code
20. The parent reported `ok`; Shell returned without Guru. Its ISO was
uploaded with the same SHA-256 verification, then ejected and deleted.

CD0 was empty before these tests and after eject. All four temporary network
test ISOs were deleted. Settings values `[2, 3, 1, 0, 0]`, revision
`2079302152`, ROM paths, empty CD0/DF0, and existing DF1
`NovusQueue-20261119.adf` matched the pretest snapshot.

## BFEXTU code generation

Fresh M68020 `stdcheck` Hunk: 963,492 bytes; SHA-256
`e79bdd92462204cc8164b340fd44c81d33bb90f1c0e8ddca1808c02683344f75`.
Disassembly contains `bfextu %d2{10:12}, %d2` for the runtime-sourced
shift-and-mask test. The uploaded `NovusBFEXTU-20261202.iso` matched its
readback SHA-256
`3ff95611517903fbdb76f7fea0aeec6e5bbbc9bc169a199fbb7b265dfdd8dd61`.

- [`CD0:stdcheck --novus-check core`](bfextu-core.png) reported `PASS core`.
- [`CD0:stdcheck one "two words"`](bfextu-full.png) reported
  `PASS 8 runtime checks`.

Both returned to Shell without Guru. CD0 was empty before upload; it was
ejected afterward, and the test ISO was deleted. ROM paths, empty CD0/DF0,
and existing DF1 `NovusQueue-20261119.adf` matched the pretest snapshot.

## Upstream core tests on Miggy1200

The upstream `slice::select_nth_unstable` test repeats 500-element randomized
partitions across every pivot. Its original cross-pair assertions exceeded a
2,400-second FS-UAE 68020 inactivity limit without reporting failure. The
fork now checks each side against the selected pivot. For its `i32` total
order, these assertions imply every cross-pair property; all inputs,
pivots, and selection calls remain. The first and descending checks were
equivalent across 42,648 exhaustive small-array cases. The comparator check
also validates the right side when the pivot is first, which the old nested
loop skipped; exhaustive small-array comparison found no other difference.
The modified test passed on host Rust too.

Fresh `coretests` Hunk: 3,459,492 bytes; SHA-256
`9a438ea2fa01e87a001c7a7061d7158b4736886c3d06b16dfe81269ada16cb39`.
Its ISO passed upload/readback SHA-256 verification
(`9cf5b8e1a94dd9e3ef7114cb78c33a6adc9e85e48df6d1bbeef9c1b66691a309`).
[`CD0:coretest --test-threads=1 --exact slice::select_nth_unstable`](upstream-core-select-nth.png)
passed 1, failed 0, filtered 2,976 in 376.16 seconds on Miggy1200. The same
Hunk passed 1/1 on FS-UAE 68020 in 431.13 seconds. Shell returned without
Guru. The ISO was ejected and deleted; settings values, revision, ROM paths,
empty CD0/DF0, and existing DF1 matched the pretest snapshot. This focused
hardware result does not establish a full Miggy1200 `coretests` run. The same
Hunk later passed all 2,725 selected cases in one FS-UAE 68020 boot, with
5 upstream ignored and 247 panic-abort cases filtered; see the
[stdlib audit](../../toolchain/STDLIB_PORT_AUDIT.md).

The same Hunk's [`unicode::lt`](upstream-core-unicode-lt.png) passed 1/1 on
Miggy1200 in 79.11 seconds and returned to Shell without Guru. It also passed
on FS-UAE 68020 in a fresh boot. In a long FS-UAE isolated batch,
`unicode::lowercase` passed but the subsequent `unicode::lt` command produced
no result file; a fresh boot launched `lt` normally. A later full single-boot
FS-UAE 68020 run passed both cases. The earlier shared-boot stall remains
unexplained; it was not a Unicode assertion failure.
The ISO was reuploaded with the same verified SHA-256, then ejected and
deleted. Board settings again matched the pretest snapshot.

The same Hunk's
[`num::flt2dec::strategy::dragon::exact_sanity_test`](upstream-core-dragon-exact.png)
passed 1/1 on Miggy1200 in 356.16 seconds and returned to Shell without Guru.
Its Rock Ridge/Joliet ISO upload/readback matched SHA-256
`71e56c6aad63fb95b4bab919726077e9503fc5700e74aee13f2e10a1aca72611`;
the ISO was ejected and deleted afterward, with board settings restored.
The identical M68020 Hunk passed this case on FS-UAE 68020 in 472.20 seconds
in a fresh boot (472.19 seconds in the longer replay), and on FS-UAE 68040 in
12.71 seconds. Because binary bytes were identical, this comparison measures
emulator CPU-profile behavior, not M68040 code generation.

Fresh `coretests` Hunk linked with the `BFEXTU` backend: 3,459,756 bytes;
SHA-256 `f487d9fbe327b9f24eba1b7aecfdec0a76e346684df7310d0efc7908314c3ce3`.
The 3,512,320-byte test ISO passed upload/readback SHA-256 verification
(`80be00b504a1a662ff46ad534db0a9329ebfb04441b2bdbe7cdecab8000fd201`).

`CD0:coretest num::u32 --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic`
reported 45 passed, 0 failed, 0 ignored, and 2,932 filtered in 36.72 seconds.
[Screenshot](upstream-core-u32-bfextu.png) shows the Shell prompt returned
without Guru. CD0 was empty before the run and after eject; the temporary ISO
was deleted. Settings values, ROM paths, empty DF0, and existing DF1
`NovusQueue-20261119.adf` matched the pretest snapshot.

## Upstream alloc UTF-8 count on Miggy1200

Fresh M68020 `alloctests` integration Hunk: 2,966,308 bytes; SHA-256
`05600c3fa2a7eb538974142ce3ef1dd3676e652b7d831ba9d5ce108e80ec8c45`.
The `NovusAlloc-20261203.iso` upload/readback matched SHA-256
`c0044685181de16d4f95b73c376b4ac8dbed69ba98ff3f8cbb2a43bd325c3e7c`.
[`CD0:alloctest --exact str::utf8_char_counts`](upstream-alloc-utf8-count.png)
passed 1, failed 0, filtered 1,502, and returned to Shell without Guru.
The screenshot SHA-256 is
`048b4003718a586940407dab018ced378be48fa6b2f55c958f5d4ac3d6b0b64e`.
CD0 was empty before and after; the temporary ISO was ejected and deleted.
Settings values `[2, 3, 1, 0, 0]`, revision `2079302152`, ROM paths, empty
CD0/DF0, and existing DF1 `NovusQueue-20261119.adf` matched pretest state.
The board had about 20 MiB Fast RAM, below the 64 MiB used for the full FS-UAE
integration run. This focused result was followed by the full hardware run
recorded below.

The same verified Hunk and ISO then ran nine integration groups with
`CD0:alloctest -Z unstable-options --test-threads=1 --exclude-should-panic GROUP::`:

| Group | Passed | Ignored | Final screen |
| --- | ---: | ---: | --- |
| `arc` | 17 | 1 | [result](upstream-alloc-arc.png) |
| `rc` | 78 | 2 | [result](upstream-alloc-rc.png) |
| `boxed` | 6 | 1 | [result](upstream-alloc-boxed.png) |
| `thin_box` | 16 | 0 | [result](upstream-alloc-thin-box.png) |
| `vec` | 128 | 15 | [result](upstream-alloc-vec.png) |
| `vec_deque` | 99 | 7 | [result](upstream-alloc-vec-deque.png) |
| `string` | 46 | 1 | [result](upstream-alloc-string.png) |
| `slice` | 98 | 1 | [result](upstream-alloc-slice.png) |
| `str` | 173 | 0 | [result](upstream-alloc-str.png) |
| **Total** | **661** | **28** | |

All nine groups failed 0 and returned to Shell without Guru. `thin_box`
includes the 64-byte-aligned case; the `str` group includes the UTF-8 count
case above. The uploaded ISO matched SHA-256
`c0044685181de16d4f95b73c376b4ac8dbed69ba98ff3f8cbb2a43bd325c3e7c`
on readback. CD0 was ejected and the temporary ISO deleted afterward;
settings values, revision, ROM paths, empty CD0/DF0, and existing DF1 matched
the pretest snapshot. Remaining cases were covered by the full run below.

Additional focused integration groups from the same Hunk passed:

| Group | Passed | Ignored | Final screen |
| --- | ---: | ---: | --- |
| `fmt` | 8 | 0 | [result](upstream-alloc-fmt.png) |
| `io` | 127 | 2 | [result](upstream-alloc-io.png) |
| `collections` | 37 | 3 | [result](upstream-alloc-collections.png) |
| `linked_list` | 1 | 0 | [result](upstream-alloc-linked-list.png) |
| `sync` | 41 | 0 | [result](upstream-alloc-sync.png) |
| `c_str2` | 19 | 0 | [result](upstream-alloc-c-str2.png) |
| `num` | 12 | 0 | [result](upstream-alloc-num.png) |

All seven groups failed 0 and returned to Shell without Guru. Then
`CD0:alloctest -Z unstable-options --test-threads=1 --exclude-should-panic --skip sort::`
ran the complete non-`sort` selection in one process. Its
[final screen](upstream-alloc-nonsort-full.png) reports 913 passed, 0 failed,
32 ignored, and 558 filtered. Screenshot SHA-256 is
`8c7aa34ab551b4409dc7adb35080108d362d7234a67340dc73582f5732c60281`.
This run returned to Shell without Guru. The 558 filtered include all 438
`sort` cases and 120 panic-abort cases. The ISO upload/readback again matched SHA-256
`c0044685181de16d4f95b73c376b4ac8dbed69ba98ff3f8cbb2a43bd325c3e7c`.
CD0 was ejected and the temporary ISO deleted; settings values, revision,
ROM paths, empty CD0/DF0, and existing DF1 matched pretest state.

The same Hunk then passed the entire `sort::` group with
`CD0:alloctest -Z unstable-options --test-threads=1 --exclude-should-panic sort::`.
The [final screen](upstream-alloc-sort-full.png) shows 326 passed, zero failed,
112 ignored, and 1,065 filtered. Screenshot SHA-256 is
`5be84fa10607c9f67d62794cc3b6c5ec446c57275b6ed243fd079cf26abc4994`.
It returned to Shell without Guru.

The complete integration selection then ran in one process with
`CD0:alloctest -Z unstable-options --test-threads=1 --exclude-should-panic`.
The [final screen](upstream-alloc-integration-full.png) shows 1,239 passed,
zero failed, 144 ignored, and 120 filtered. Screenshot SHA-256 is
`87df945bc156103db4a03e47ba2411a4e2595cbef1f1a4acf3515bc24181b939`.
It returned to Shell without Guru. Both runs used the same 2,966,308-byte
M68020 Hunk (SHA-256
`05600c3fa2a7eb538974142ce3ef1dd3676e652b7d831ba9d5ce108e80ec8c45`)
from the ISO whose upload/readback matched SHA-256
`c0044685181de16d4f95b73c376b4ac8dbed69ba98ff3f8cbb2a43bd325c3e7c`.
CD0 was ejected and the temporary ISO deleted. Settings values
`[2, 3, 1, 0, 0]`, revision `2079302152`, ROM paths, empty CD0/DF0, and
existing DF1 `NovusQueue-20261119.adf` matched the pretest snapshot.

## Full upstream core suite and hardware divide check

The M68020 `coretests` Hunk (3,459,492 bytes; SHA-256
`9a438ea2fa01e87a001c7a7061d7158b4736886c3d06b16dfe81269ada16cb39`)
ran `CD0:coretest -Z unstable-options --test-threads=1 --exclude-should-panic`
on Miggy1200. The [final screen](upstream-core-unit-full.png) reports 2,725
passed, 0 failed, 5 ignored, and 247 panic-abort cases filtered. It returned
to Shell without Guru. Screenshot SHA-256 is
`e8f2eda00929ce3a9e81677f1ce2d068cbee582ca65862f65816eae6d12799ba`.
The ISO upload/readback matched SHA-256
`9cf5b8e1a94dd9e3ef7114cb78c33a6adc9e85e48df6d1bbeef9c1b66691a309`.

The changed M68020 `stdcheck` Hunk (SHA-256
`542efc45b18525185c1e2a771faaf6f38be1b0b8d924e30487d8c948cdb919a2`)
then ran `CD0:stdcheck one "two words"`. The
[final screen](novus-div-hardware-full.png) reports `PASS 8 runtime checks` and
shows Shell prompt after the run, without Guru. Screenshot SHA-256 is
`baea22a69355ec454767c6447183eaa2dbccf5098920ab8c4c3aee22efd9f3e2`.
Its ISO upload/readback matched SHA-256
`4c5ef152b72d3a035e3ecb0a31b3e5a5f5756ff79264ddfd9b30048c3b916df4`.
That Hunk includes runtime-sourced signed and unsigned 64-bit divide vectors.
Both test ISOs were ejected and deleted; directory listing confirmed neither
remained on the board. RPC 31 matched the pretest snapshot: settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original Kickstart and disk-boot
ROM paths, empty CD0/DF0, and DF1 `NovusQueue-20261119.adf`.

## Final upstream std unit Hunk on Miggy1200

The final M68020 `stdunit` Hunk (1,828,460 bytes; SHA-256
`f1641892162b43b072fd6329bb0294f49a1e48fdf147bd96eecbaca73773d585`)
ran `CD0:stdunit -Z unstable-options --test-threads=1 --no-capture
--exclude-should-panic` in one process. The
[final screen](upstream-std-unit-full.png) reports 358 passed, 0 failed,
12 ignored, and 11 panic-abort cases filtered. Shell returned without Guru.
Screenshot SHA-256 is
`9a5cc78d3f85628a6d6d7c3b3035486f9d716ee9294199618e370cd44ca5c096`.
The Rock Ridge/Joliet ISO upload and readback matched SHA-256
`c86eda2b06d5d4f238e9c355a307d7d56125b4f7eefe53f415ef33cc6bcd85f7`.
Afterward CD0 was ejected and the ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`.

## Fallible std allocation on Miggy1200

Changed M68020 `stdcheck` Hunk: 965,748 bytes; SHA-256
`c12cdd73698906c7087b9aec326f1fe11245f7ec20534d4ff79292865577e4d0`.
The Rock Ridge/Joliet ISO upload and readback matched SHA-256
`060fc7ad897d2c48f58853dd87a7f172cf2d831fe4f565dc5749c1e979d941ff`.

[`CD0:stdcheck --novus-check memory`](std-oom-memory.png) passed after
`Vec::try_reserve_exact` rejected a request 64 MiB above reported free memory,
then a 16-byte reservation and write succeeded. Screenshot SHA-256 is
`97b4ec5d05022e5711dba04552c4a24d6221b6dce947db20a05e78fcc71987ee`.
The [full eight-group run](std-oom-full.png) also passed and returned to Shell
without Guru; screenshot SHA-256 is
`f23b8a73aebff2686eff0770324af3612fd494a7e476ee7297e53d4a4eb4ad7a`.
Focused memory passed FS-UAE 68020/30/40/60, and the full suite passed FS-UAE
68020 using the same M68020 Hunk. The other profiles check runtime
compatibility, not CPU-specific code generation.
CD0 was ejected and the ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`.

## Failed reallocation preserves Vec on Miggy1200

Follow-up M68020 `stdcheck` Hunk: 966,188 bytes; SHA-256
`63269c62489c80248826c922097f954dbcf0a6e5436ef941a6241c21e92122fc`.
It checks that failed growth of a nonempty `Vec` preserves pointer, length,
and contents, then a small growth succeeds. The Rock Ridge/Joliet ISO upload
and readback matched SHA-256
`ff48e9bca746a97f6cd35a83bda8463b3c35497a35997dfb787aa5ad734e49a7`.

[`CD0:stdcheck --novus-check memory`](std-realloc-memory.png) passed and
returned to Shell without Guru; screenshot SHA-256 is
`24e4bce0afb3a81c31abf2f2daefb5561f200a9536bea06ddefa39d6f5c794c4`.
The [full eight-group run](std-realloc-full.png) also passed and returned to
Shell without Guru; screenshot SHA-256 is
`1784780a11a135a9ca88d3b68d58d343c900b2ff6c63ee53c91b5554dd8a3428`.
Focused memory passed FS-UAE 68020/30/40/60, and the full suite passed
FS-UAE 68020, with the same M68020 Hunk. CD0 was ejected and ISO deleted;
RPC 31 matched pretest settings `[2, 3, 1, 0, 0]`, revision `2079302152`,
original ROM paths, empty CD0/DF0, and DF1 `NovusQueue-20261119.adf`.

## CPU and FPU feature separation

After separating integer CPU features from FPU features in LLVM and Rust,
the fresh M68020 `stdcheck` Hunk (966,188 bytes, SHA-256
`ba8133837fcdf53149a990a298896bd6b4c7f94409655bd2256eeb1da381b717`)
ran `CD0:stdcheck one "two words"` on Miggy1200. The
[final screen](novus-cpu-feature-full.png) shows `PASS 8 runtime checks`,
Shell prompt, and no Guru. Screenshot SHA-256 is
`5ef38cd99044188ae4948581c710dc8b650db0ffd7f613eb73168a935cedd351`.
The uploaded ISO readback matched SHA-256
`4242561c923ab1397a6d66570bed11bd75ba139e0b52416e021eed1c2de957bb`.
The same Hunk passed all eight groups on FS-UAE 68020. A separate
M68060 soft-float Hunk (977,588 bytes, SHA-256
`a5334c797dae1cc8f124fde9f6e813a94b9f9e3c4bc34ad93af5556d3af8d347`)
passed all eight groups on FS-UAE 68060. Codegen checks show its 64-bit
multiply calls `__muldi3` instead of emitting the M68060-trapping wide
`MULU.L`; no physical M68060 run is available.
CD0 was ejected and the test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`.

## Expanded portable SIMD on Miggy1200

Fresh M68020 `stdcheck` Hunk: 968,092 bytes, SHA-256
`5f4c43f381dfbb7e0348f909af8cfb3c3e6beffc246a64a5182c514e1cfe5851`.
Its SIMD check now includes two-lane `u64` and `f64` multiplication, eight-lane
`i16` addition, and partial 16-lane `u8` load. CPU-selected M68020 and M68060
Hunks passed focused and full suites on matching FS-UAE profiles; the M68060
Hunk is not qualified on physical hardware.

The Amiga ISO contained `STDCHECK` and passed upload/readback SHA-256
`cdebfa93b97632c6e27bfd6142a68a800ab68d6a452a2a38d30e006570d1ef78`.
[`CD0:stdcheck --novus-check simd`](novus-simd-expanded-focused.png) reported
`PASS simd`; screenshot SHA-256 is
`8cc56f87c8128c30b45ec523309a867e3d992ab9a40dacbded969fc7a26d0bb5`.
[`CD0:stdcheck one "two words"`](novus-simd-expanded-full.png) reported
`PASS 8 runtime checks`; screenshot SHA-256 is
`35152ae0bef6247c12260c9224e9640efdb53883182274fba631ec38e692ddd6`.
Both returned to Shell without Guru. CD0 was ejected and test ISO deleted;
media listing no longer contains it. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`.

## SIMD gather and scatter on Miggy1200

Fresh M68020 `stdcheck` Hunk: 968,940 bytes, SHA-256
`75fc9ab55ba3d5fad3218b05cb9bab2af1cdeb1300a3ba8cf22976cb2ba9e37e`.
Its focused SIMD check exercises safe gather/scatter with valid, out-of-bounds,
and masked indices. `CD0:stdcheck --novus-check simd` reported `PASS simd`.
[`CD0:stdcheck one "two words"`](hardware-simd-gather-full.png) reported
`PASS 8 runtime checks`, returned to Shell without Guru, and yielded screenshot
SHA-256 `7043b2b99bddcc111a2eb9ddc1265f14b3fad201bbe0fc9d010de437a5ae71ba`.
The ISO upload/readback matched SHA-256
`f4f177f7ac833dc36802c635958980575da8ba69877fa806001a6e78736f593f`.
Matching M68020 and M68060 soft-float Hunks passed focused and full suites on
FS-UAE 68020 and 68060 respectively; the M68060 Hunk was 980,340 bytes,
SHA-256 `b82bd89163dc5b21f1441d891c31ed6f0d4661951a849651a309ff9ec1e3c73f`.
CD0 was ejected and the test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`; media listing found no test ISO.

## Foreign DOS timed wait on Miggy1200

A new `NP_Entry` child regression exposed an immediate `Condvar::wait_timeout`
result on FS-UAE 68020: the child returned code 7 instead of waiting at least
40 ms for a requested 60 ms timeout. `WaitSignal::can_delay()` had used signal
ownership as a proxy for whether DOS `Delay` was legal. It now checks the
current task's `NT_PROCESS` node type. A foreign DOS process may own a temporary
signal and still call `Delay`; a bare Exec task may not.

The corrected M68020 `stdcheck` Hunk is 969,452 bytes, SHA-256
`a99ff25fcb05bfd7224822a671b7681dae721cd43aca02c01997571b783ff2b0`.
[`CD0:stdcheck --novus-np-exit-check`](hardware-np-timed-wait.png) reported
`PASS NP_ExitCode` and returned to Shell without Guru; screenshot SHA-256
`6b9fee32699bb33d63df676df44932c484fc4c2f0090b7ab105c738ca688db9d`.
[`CD0:stdcheck one "two words"`](hardware-np-timed-wait-full.png) reported
`PASS 8 runtime checks` and returned to Shell without Guru; screenshot SHA-256
`7d4adedaf4244288eada75c26540a56e455c44aafb179cf6b954d5e0b38931b8`.
The ISO upload/readback matched SHA-256
`083da5c4360168e6b2b1df3b901141e4035a4f027d1f2c462e8435ba7172cbbb`.
Matching CPU-selected M68020 and M68060 soft-float Hunks passed focused and
full suites on FS-UAE 68020/68060. The M68060 Hunk is 980,868 bytes,
SHA-256 `f14c3b8534377a2ef7cc7f9a40389eb71a8a6c65b18e9af2312b80eb905f070d`.
CD0 was ejected and test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`; media listing found no test ISO.

## CPU-selected upstream std unit suite

Fresh M68020 `std` unit Hunk built from current Rust and LLVM source:
1,829,884 bytes; SHA-256
`867be2ed4f8fe64d245fdb8ba541f69d0bf66d71c2919b50202e81b5b8c7992c`.
The Rock Ridge/Joliet ISO upload and readback matched SHA-256
`95e3abd8c291e7891c22e443928b480bf12b15f0ec16130d4501cc880f713a9c`.
Miggy1200 ran `CD0:stdunit -Z unstable-options --test-threads=1 --no-capture
--exclude-should-panic` in one process. [Final screen](stdlib-cpu-selected-unit-full.png)
reports 358 passed, zero failed, 12 ignored, and 11 filtered in 272.72 seconds;
Shell prompt returned without Guru. Full-resolution screenshot SHA-256:
`d1e712c841d1b1683f4697a9f51a8e606a3d8b12cc0da8929a43f7f45b6a6d23`.
The same Hunk passed the full selected suite on FS-UAE 68020. Fresh M68030,
M68040, and M68060 CPU-selected Hunks also passed on matching FS-UAE profiles;
see [stdlib audit](../../toolchain/STDLIB_PORT_AUDIT.md). Ignored and filtered
cases remain unqualified.

CD0 was ejected and the test ISO deleted. RPC 31 settings matched the pretest
SHA-256 `6d79659b0e0d0e8e7d291324a17b6d82ebe65ef85686f6beede3666bdf09bdfe`;
the media listing contains no test ISO.

## Upstream std unit suite after foreign-process timed-wait fix

Fresh M68020 upstream `stdunit` Hunk after the `WaitSignal::can_delay` fix:
1,827,968 bytes, SHA-256
`a01bffbc583cd8b02d1e990debe0909f49c333335c5d8e19347f605da364269b`.
The Rock Ridge/Joliet ISO passed upload/readback SHA-256 verification
(`62e74ce2037d45793f6071f049bf977a14e5d5ddb76b8fc5bc2ea0e9d8cc9c6b`).
[`CD0:stdunit --test-threads=1 --no-capture -Z unstable-options --exclude-should-panic`](upstream-std-after-wait-fix.png)
passed 358, failed 0, ignored 12, and filtered 11 panic-abort cases on
Miggy1200 in one run. Shell returned without Guru. Screenshot SHA-256 is
`ae725b19e56fda765f201b9bd11ec792da4b6a89c672596e9e9ab17705c4314c`.
The exact Hunk passed the same selected suite on FS-UAE 68020 in 317.98
seconds. CD0 was ejected and the test ISO deleted; RPC 31 matched pretest
settings, revision, ROM paths, empty CD0/DF0, and existing DF1. Media listing
found no test ISO.

## Bare Exec-task sleep and timed synchronization

`std::thread::sleep` previously called DOS `Delay` from a bare Exec task. A
real `AddTask` probe failed to finish within the FS-UAE runner's 90-second
limit. After sleep used `timer.device`, the probe completed; extending it to
check a 60 ms `Condvar::wait_timeout` exposed an immediate timeout on FS-UAE.
The futex wait now polls with one scoped timer request, checking for wakeups
every 20 ms. Both 60 ms waits must last at least 40 ms in the probe.

Fresh M68020 `stdcheck` Hunk: 988,900 bytes, SHA-256
`0c120a7f5bbf7b6da4e0650acb7875e3a87d1b6c81ed6aa68ac218f5069444ee`.
Its Rock Ridge/Joliet ISO passed upload/readback SHA-256 verification
(`970cfdbbcd3623e37e1ed5b31d4778f50332248b547484c593922622348853c2`).
[`CD0:stdcheck --novus-bare-sleep-check`](hardware-bare-task-timeout.png)
reported `PASS bare task sleep and timeout` on Miggy1200; screenshot SHA-256
`65d954fe2daaf242dfadd83bde882f580f1946cfd87ee6f81fc81fd10e4b87bd`.
[`CD0:stdcheck --novus-check time`](hardware-bare-task-timeout-time.png)
reported `PASS time`; screenshot SHA-256
`45a09e5941e54d2a82f28077f01b10b29bfdd1f7ef96b47f42be7daa2fc3d39a`.
Both returned to Shell without Guru. The same Hunk passed focused bare-task
checks on FS-UAE 68020/30/40/60 and the full eight-group runtime suite on
FS-UAE 68020. CPU profile runs use one M68020-selected Hunk and establish
runtime compatibility only.

CD0 was ejected and test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`; media listing found no test ISO. Native
evidence for this Hunk covers the focused bare-task and time checks; its full
eight-group run was checked in FS-UAE 68020.

## Bare Exec-task condition-variable notification

The real `AddTask` probe now covers notification during a timed wait as well
as the earlier sleep and timeout checks. Main task sets a shared condition and
calls `Condvar::notify_one` while bare task waits with a 500 ms deadline. The
bare task must observe the condition before timeout, then finish before Hunk
unload.

Fresh M68020 `stdcheck` Hunk: 989,796 bytes, SHA-256
`0df17be8f43e888c4a6066e6fe91caddb3b3b9250c7a76fd3fe94c0b516f1010`.
Its Rock Ridge/Joliet ISO passed upload/readback SHA-256 verification
(`b5b8102c07e0992eb19366aeefe98b046ed5c3b2304c202fa40d70b8b4726546`).
[`CD0:stdcheck --novus-bare-sleep-check`](hardware-bare-task-notify.png)
reported `PASS bare task sleep, timeout, and notify` on Miggy1200; screenshot
SHA-256 `e3897b075a75ad4c16eee8dddac49642594021f8353e67a5a21cf76e7308671e`.
[`CD0:stdcheck --novus-check time`](hardware-bare-task-notify-time.png)
reported `PASS time`; screenshot SHA-256
`4e8685770059c0d8ad6d2356ffdba272f9020a234f68468580060c8d1c7a3aac`.
Both returned to Shell without Guru. The exact Hunk passed focused bare-task
checks on FS-UAE 68020/30/40/60 and the full eight-group runtime suite on
FS-UAE 68020. These are compatibility runs of one M68020-selected Hunk, not
CPU-specific codegen tests.

CD0 was ejected and test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`; media listing found no test ISO.

## AmigaOS `OsStr` byte extension and raw filename

Fresh M68020 `stdcheck` Hunk: 993,452 bytes, SHA-256
`9c949717b8ee9b97921a55477411222d1dcc9aad61aee5bc0b95845a03020211`.
The test constructs an invalid UTF-8 `OsString` with byte `0xe9`, checks
`std::os::amigaos::ffi` byte access, then writes, reads, and removes a real
AmigaDOS file with that name. The full eight-group suite passed on FS-UAE
68020 and Miggy1200. The uploaded Rock Ridge/Joliet ISO passed SHA-256
readback (`12268f5c995332620fb6fecdec37f51ba99312e41e48287d39286f4b78974daa`).
[`CD0:stdcheck one "two words"`](hardware-ffi-raw-name.png) reported
`PASS 8 runtime checks` and returned to Shell without Guru; screenshot SHA-256
`2b0d2b3797719e9e8a2e2bb1a58ab1278b4c339a1f2ea7ce11cba8b55f56481b`.

CD0 was ejected and test ISO deleted. RPC 31 matched pretest settings
`[2, 3, 1, 0, 0]`, revision `2079302152`, original ROM paths, empty CD0/DF0,
and DF1 `NovusQueue-20261119.adf`; media listing found no test ISO.
