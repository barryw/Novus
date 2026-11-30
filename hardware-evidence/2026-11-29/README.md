# Miggy1200 Rust UTC conversion — 2026-11-29

- Built `stdcheck` with Novus Rust/LLVM for `m68020-unknown-amigaos`: 459,328-byte executable Hunk, mode `0755`, SHA-256 `4a243fa29302457976582f92fa6a7b1991d90ce80b680118c58a20e958579d6f`.
- Packaged `NovusTimeUtc-20261129.iso`; Miggy1200 upload readback matched SHA-256 `9eb7afb0234f478eebd878eaedfef153bf01ce49f993b44bdd982200a2958916`.
- Ran `CD0:stdcheck one "two words"` in Miggy1200 Shell. `locale.library` returned GMT offset `-300` minutes; `SystemTime` produced Unix timestamp `1795954083`. All eight runtime groups passed, and program returned to Shell without Guru. [Screenshot](stdcheck-utc-miggy.png).
- Board clock was about 47 minutes behind host at capture, so this hardware run checked the conversion against native DOS `DateStamp` and locale offset. A separate FS-UAE run with AmigaOS 3.2 `locale.library` passed a host UTC cross-check within six seconds. Positive GMT offsets remain untested.

## AmigaDOS process exit callback

- Built a focused `NP_ExitCode` probe into `stdcheck`. A child created by `CreateNewProcTagList` returned 9; the register ABI trampoline delivered 9 to the parent. The callback enters `Forbid` before publishing completion, keeping its code and data live until DOS removes the child.
- Final 460,032-byte executable Hunk, mode `0755`, SHA-256 `15fbc8016dcb3884b0be239dcdcc47e45ac963b47118ce154a3ef9d380b07abd`, passed the isolated probe in FS-UAE and [on Miggy1200](np-exit-miggy.png). The same binary passed [all eight default runtime groups](np-exit-default-miggy.png) on Miggy1200 and returned to Shell without Guru.
- `NovusNpExitSafe-20261129.iso` upload readback matched SHA-256 `5ff1a9267aebb05eea0680c7482c95c16b48c3d2934f54d57a18cb15b507a5dc`.
- Probe established completion callback feasibility before `Command::spawn` was implemented below.

## Rust `Command::spawn`

- Added AmigaOS `Command::spawn` using `LoadSeg`, `CreateNewProcTagList`, `NP_Arguments`, owned stream handles, and `NP_ExitCode`. Parent-exit callback waits for active children before unloading its code; a dropped `Child` remains safe. `kill()` returns `Unsupported` while a child is running because AmigaDOS has no force-termination primitive with Rust's contract.
- Focused FS-UAE checks passed asynchronous `try_wait`, repeated `wait`, exit status, quoted arguments, file-backed stdin/stdout/stderr, child cwd, `PROGDIR:` and `current_exe`, missing executable/volume errors, and a child whose handle is dropped before parent exit. `Command::status()` regression and default eight-group suite also pass.
- Final 474,804-byte executable Hunk, mode `0755`, SHA-256 `bc3750cb7a9dba9cba011261d07336e1f181a30f27f09ecf647b1e9a4c8ca421`. Miggy1200 passed [focused spawn](spawn-miggy.png), [dropped-child parent exit](spawn-detached-miggy.png), and [eight default groups](spawn-default-miggy.png); each returned to Shell without Guru.
- `NovusSpawnFull-20261129.iso` upload readback matched SHA-256 `f946a7ebadb3a88334bc123dc75acf3af3f8d7ad65907bf3af1ca1b1e8330884`.
- At this checkpoint, `Command::output`, pipes, environment overrides, bare-name Shell path search, and running-child force termination remained unsupported or unqualified. `status()` still used Shell execution; the next checkpoint replaced it.

## Unified `Command` execution

- `Command::status()` now calls the same native `spawn()+wait()` path. This removes duplicate Shell command assembly, returns `NotFound` for a missing executable, and supports separate stdout/stderr redirection on DOS V47.
- Final 473,456-byte executable Hunk, mode `0755`, SHA-256 `7bdda85833c2e34fc42488084bf701815f1472781936b015369af84e6d47cbd8`. FS-UAE passed `command`, `command-missing`, `spawn`, `spawn-detach`, and default modes. Miggy1200 passed [command with separate stderr](command-status-miggy.png), [missing command](command-missing-miggy.png), [spawn](command-spawn-miggy.png), and [all eight default groups](command-default-miggy.png); each returned to Shell without Guru.
- `NovusCommandUnified-20261129.iso` upload readback matched SHA-256 `f72690c0955a55f4caf7dcd09cee6b26835d26f61b95f29debcd65ca6a2e7fda`.
- Bare-name Shell path search, environment overrides, `output()`/pipes, and running-child force termination remain open.

## Explicit DOS lock ownership and concurrent children

- Added four simultaneous child launches to `stdcheck`, then waited in reverse order. First build incorrectly unlocked explicit `NP_HomeDir` and `NP_CurrentDir` locks after `CreateNewProcTagList` succeeded. FS-UAE passed, but Miggy1200 stalled during spawn; [failure capture](lock-ownership-regression.png). This change was reverted: AmigaDOS takes ownership of explicit locks on success and leaves them with the caller on failure. The failure reinforces why each changed Hunk needs hardware validation.
- Final 474,296-byte executable Hunk, mode `0755`, SHA-256 `b678942692670422f07554be9b4cb18b5c32a39a6b11cd52c1100b9f6d02d74d`. Miggy1200 passed [four concurrent children](concurrent-spawn-miggy.png) and [all eight default groups](concurrent-default-miggy.png), returning to Shell without Guru. The default command was `CD0:stdcheck one "two words"`.
- `NovusConcurrent-20261129.iso` upload readback matched SHA-256 `cdd8b63c4eb4c74d6219cdd1d6e194aae8119bf38847cae3d04f0f34fb5b78fe`. ISO was ejected after tests.

## Child current-directory program lookup

- `Command::spawn` now resolves a relative program against `Command::current_dir` before `LoadSeg`. The parent performs `LoadSeg` before the child's `NP_CurrentDir` takes effect; without this fix, `Command::new("stdcheck").current_dir("RAM:std-child-program-dir")` looked in the parent's directory and failed. The regression copies the executable to that RAM: drawer, launches it by bare name, waits for exit code 9, then removes the copy.
- Final 475,148-byte executable Hunk, mode `0755`, SHA-256 `b485cd1e99fe0174992ae7137ae7faea6a2b072ff05559d6cf5a90bbaf7a3ec0`. FS-UAE passed focused spawn and eight default groups. Miggy1200 passed [focused spawn including child cwd lookup and four concurrent children](child-cwd-spawn-miggy.png), then [all eight default groups](child-cwd-default-miggy.png); both returned to Shell without Guru.
- `NovusChildCwd-20261129.iso` upload readback matched SHA-256 `a1308d9542c4f435eb5ec9182db021eb1fabbe873ef1a24879ad046007cfb4f5`. ISO was ejected after tests.

## Shell command path and Rust worker processes

- Bare `Command` names now search current directory, CLI path locks, then `C:`. The loader temporarily selects each path lock in the calling DOS process, loads and locks the executable, then restores the caller's directory. This preserves volume identity and avoids truncating a `NameFromLock` path. Rust worker threads are separate DOS processes without a CLI; their command lookup reads the main process's CLI path. The NDK `Process.pr_CLI` offset (172) and `CommandLineInterface.cli_CommandDir` offset (8) were checked with target Clang against NDK 3.2R4 headers. [AmigaOS DOS reference](https://developer.amigaos3.net/sites/default/files/downloads/2024-10/Amiga_ROM_Kernel_Reference_Manual_DOS.pdf).
- FS-UAE path test first passed main-process lookup. An added worker lookup failed before the main-CLI fix (`FAIL path search` at `worker.join()`) and passed afterward. The final test checks main and worker lookup, correct child `PROGDIR:`, a missing bare command returning `NotFound`, and `C:Version` fallback when installed.
- Final 480,768-byte executable Hunk, mode `0755`, SHA-256 `634f0a85b939a0243cd150cda016d8ff7481d13afc0ceaf1cd8a2626c9199bd4`. FS-UAE passed path, spawn, and all eight default groups. Miggy1200 passed [path lookup and `C:` fallback](command-path-worker-miggy.png), [spawn](command-path-worker-spawn-miggy.png), and [all eight default groups](command-path-worker-default-miggy.png); each returned to Shell without Guru.
- `NovusPathWorker-20261129.iso` upload readback matched SHA-256 `1c1c6691ac239216203633a692bdbb58c75fbcbb2e22054938fd12e483c038fa`. The temporary `Path CD0:PathBin ADD` entry was removed and ISO ejected after tests.

## Resident Shell command lookup

- Bare `Command` names now check AmigaDOS's resident segment list before files, matching Shell lookup order. `FindSegment` and positive use-count changes run under `Forbid`; `NP_FreeSeglist` stays false for resident code. The child-exit callback releases its reference before signalling completion. Internal commands retain their fixed negative use count.
- A 40-byte pure 68020 Hunk returning code 9 was registered as `novus-resident`, with no file under that command name. FS-UAE and Miggy1200 passed `Command::new("novus-resident").status()` and native internal `Why` (code 5). Miggy1200 [reported `PASS resident command`](resident-command-miggy.png), then accepted `Resident novus-resident REMOVE` without an in-use error.
- Final `stdcheck` Hunk: 482,472 bytes, SHA-256 `06fc53eb84a50b61d0f996fd51213bd48022e09c85c53b04d42ddc0a9b61625b`. The same Hunk passed [all eight default groups](resident-command-default-miggy.png) and [focused spawn including four concurrent children](resident-command-spawn-miggy.png) on Miggy1200 and in FS-UAE; Shell returned without Guru. `NovusResidentInternal-20261129.iso` upload readback SHA-256: `34fcfc4c45ae903694e107cb3d9209839864405116ada6f85f39044bb766030f`. Resident fixture was removed and ISO ejected after tests.

## `Command::output` capture

- The shared spawn path now applies its default stream setting; `output()` closes default stdin and captures stdout and stderr through uniquely named files in `temp_dir()`. Captures are read after child exit and their directory is removed on success and error.
- Focused tests cover separate `stdout`/`stderr` bytes, two calls on one `Command`, explicit null stdout, piped-stdin EOF, missing executable error, 70 KB binary stdout plus 40 KB binary stderr through explicit `Stdio::piped()`, and no new capture directory left behind. Final `stdcheck` Hunk: 491,936 bytes, mode `0755`, SHA-256 `e1aab54c1e295af8e9e4ee59131492fae53f6565eda8682520245de5faf1ba84`. FS-UAE passed focused output, focused spawn, and all eight default groups. Miggy1200 passed [output](command-output-miggy.png), [spawn including four concurrent children](command-output-spawn-miggy.png), and [all eight default groups](command-output-default-miggy.png); each returned to Shell without Guru.
- `NovusOutputLarge-20261129.iso` upload readback SHA-256 `369e25e7894f800fb29290fecab8f5d1eba0dc57a96f99757a474d6e6d62c2e3`. ISO ejected after tests. At this point live pipes remained unsupported; capture required writable temporary storage and separate stderr capture required AmigaDOS V47.

## AmigaDOS pipes and `Stdio::piped()`

- [AmigaOS DOS reference](https://developer.amigaos3.net/sites/default/files/downloads/2024-10/Amiga_ROM_Kernel_Reference_Manual_DOS.pdf), §13.4, documents Queue-Handler `PIPE:` naming, `MODE_OLDFILE` readers, `MODE_NEWFILE` writers, and partial-block buffering. `std::io::pipe()` now opens unique named endpoints; Rust writes call DOS `Flush()` so one-byte reads complete while writer stays open. `Command::spawn` now accepts `Stdio::piped()` for stdin, stdout, and stderr and exposes parent endpoints through `Child`.
- FS-UAE used OS 3.2 `Queue-Handler` from Extras ADF. Focused check passed one-byte delivery, EOF after final writer clone closes, 70 KB transfer, child stdin/stdout inheritance, `Stdio::piped()` stdin, and 70 KB stdout plus 40 KB stderr captured concurrently with `wait_with_output()`. Final Hunk also passed all eight default groups, output capture, and spawn regressions in FS-UAE.
- Final `stdcheck` Hunk: 535,444 bytes, mode `0755`, SHA-256 `ac11a99eb1546655fa53e60071f9e43703c8d3700e14b43ff9834638b891ae3f`. Miggy1200 passed [pipe and child stdio](pipe-stdio-miggy.png), [all eight default groups](pipe-default-miggy.png), [output capture](pipe-output-miggy.png), and [spawn](pipe-spawn-miggy.png). Every run returned to Shell without Guru. `NovusPiped-20261129.iso` upload readback SHA-256 `6c281d3b5d74737720e8fa95dce19d24fe0b237decde06532a3e9cbce1237d51`; ISO ejected.
- FS-UAE reader-close probe found Queue-Handler accepts one write after reader closes. Unix-style `BrokenPipe` is therefore not guaranteed; older Queue-Handler versions remain unqualified.

## Reader-close pipe semantics audit

- Isolated FS-UAE probes closed a pipe reader before a one-byte write, both in the same task and with the writer moved to a Rust worker task. In both cases `PipeWriter::write` returned `Ok(1)`, DOS `IoErr` stayed zero, and the writing task received `SIGBREAKF_CTRL_C`. The [AmigaOS DOS reference](https://developer.amigaos3.net/sites/default/files/downloads/2024-10/Amiga_ROM_Kernel_Reference_Manual_DOS.pdf), §13.4, describes this signal. It also represents user interruption and Rust thread shutdown, so translating it to `BrokenPipe` would misclassify or consume those signals. The temporary diagnostic was removed; documented platform behavior remains.
- Rebuilt 538,064-byte Hunk, mode `0755`, SHA-256 `03b5ba4fb98d37c847e078dd1ba0ca6d32a4c9ac59546c3df9ea6b9fb88c7848`, passed focused pipe check in FS-UAE and on Miggy1200. Miggy1200 [passed pipe and child stdio](pipe-reader-close-audit-miggy.png) and [all eight default groups](pipe-reader-close-default-miggy.png); both returned to Shell without Guru. `NovusPipeAudit-20261129.iso` upload readback SHA-256 `4d86a971a482e64cc71121636cfd1eb8a0e12f68151e269b70e7846b676d238d`; ISO ejected.

## `DirEntry::metadata()` follows symlinks

- Amiga directory iteration caches each entry's file type for `DirEntry::file_type()` and `symlink_metadata()`. `DirEntry::metadata()` now calls `stat()` for soft links so it reports target metadata. `lstat()` continues to return cached link metadata. Native regression checks all three behaviors against a real soft link.
- Rebuilt 538,072-byte `stdcheck` Hunk, mode `0755`, SHA-256 `5a30195945a50f9018515e4a47d20a25cb3f9bfdd59cf8dac72e5c6b894e5278`, passed FS-UAE default and pipe checks. Miggy1200 passed [all eight default groups including symlink metadata](direntry-metadata-miggy.png) and [pipe regression](direntry-pipe-regression-miggy.png), both returning to Shell without Guru. `NovusDirEntry-20261129.iso` upload readback SHA-256 `b1fbacad5be127304366b327d90df6b9b7d9b675c93d7fe76184b9c4e23870cb`; ISO ejected.

## Specific errors for unsupported Rust stdlib operations

- AmigaOS `std::fs` now reports specific reasons for unavailable access/creation timestamps, atomic append, access-time updates, nofollow symlink setters, and filesystem `ReadLink` support. `std::process::Command` reports why per-child environment changes cannot be supplied at process creation. Error kinds remain `Unsupported`; no caller behavior was silently broadened.
- Public `stdcheck` checks assert error kind and useful message for append, metadata times, access-time updates, nofollow symlink operations when supported by the filesystem, and child `env`/`env_clear`. FS-UAE passed all eight default groups and focused command checks.
- Final 548,384-byte Hunk, mode `0755`, SHA-256 `3b839d31461db1cd9a972a75eb594f44382aa969ce33061e5635a860ff43dec3`, passed [all eight groups](stdlib-errors-default-miggy.png) and [focused command checks](stdlib-errors-command-miggy.png) on Miggy1200. Both returned to Shell without Guru. `NovusStdErrors-20261129.iso` upload readback SHA-256 `0c9190a0fb72ae7aa62c5a9809fd981dbac584fe172cf3e11161ec680772e529`; ISO ejected.

## Child-local `Command::env` overrides

- `Command::env` now starts a DOS child with `NP_Entry`, sets requested variables as child-local DOS variables, sets its program name, then calls `RunCommand` on the loaded executable. Launch setup reports errors to `spawn()` before it returns. Native command launches still use `NP_Seglist` when no overrides are supplied. Repeated names match AmigaDOS case-insensitively; the last value wins. `env_remove` and `env_clear` remain `Unsupported` because neither can hide a global `ENV:` variable from one child.
- Final Rust/LLVM `stdcheck` Hunk: 567,236 bytes, mode `0755`, SHA-256 `aa34c30610e7ea52a8ae6cfe4507a9871858ea8549996b02bff03b7f3842e94a`. FS-UAE passed focused command, output, resident, path search, live pipe, and all eight default groups on 68020. The same 68020-built Hunk passed focused command checks on emulated 68030, 68040, and 68060 CPUs; this checks compatibility, not CPU-specific code generation. Command tests check parent isolation, two concurrent children with different values, and repeated names with different casing.
- Miggy1200 passed [focused command](child-env-ready-command-miggy.png), [all eight default groups](child-env-ready-default-miggy.png), [output capture](child-env-ready-output-miggy.png), [live pipes](child-env-ready-pipe-miggy.png), [CLI path and native `C:Version` launch](child-env-ready-native-miggy.png), and [pure 68k resident command](child-env-ready-resident-miggy.png) on that same Hunk. Every run returned to Shell without Guru.
- `NovusChildEnvReady-20261129.iso` upload readback SHA-256 `7a9e5be91ed1b14973348fab8cb32fb33a6dd5697a0a587fe3fe8be420043b26`. Resident fixture ISO `NovusResidentReady-20261129.iso` readback SHA-256 `193da437fd6d632f5caa559e64acac8eb033e66012cfb6e889294f687a0819f1`. Temporary RAM path copy and resident entry were removed; test ISO ejected.

## `Permissions::set_readonly` preserves delete protection

- A new `stdcheck` regression set AmigaDOS delete protection, toggled Rust readonly on and off, then compared all protection bits. It failed in FS-UAE before the fix: `set_readonly(false)` cleared the unrelated delete bit. Amiga `FilePermissions::set_readonly` now changes only the write bit, matching its `readonly()` getter.
- The test uses `canonicalize` before direct NDK calls because Rust's `Path::join` can display `SYS:/...`, while raw DOS `Lock` needs a native path. A Miggy1200 diagnostic confirmed DOS error 205 for the unnormalized form. The test now reads and restores the file's original protection mask and removes its fixture.
- Final 571,036-byte Rust/LLVM Hunk, mode `0755`, SHA-256 `eb25002818b4156edc20eec8506d49d321e223a67569b29f3a8cd356a79477a0`, passed all eight default groups in FS-UAE and [on Miggy1200](readonly-preserves-delete-miggy.png). Miggy1200 returned to Shell without Guru. `NovusReadonlyNative-20261129.iso` upload readback SHA-256 `bad4d3e6189eb3b78cbd8e20b68bc6350894155ea70c533e399e8a3c94bb68cc`; ISO ejected.

## Earlier `stdcheck` CPU selection matrix

- Rebuilt final 584,332-byte `stdcheck` Hunk, including expanded `f32` checks below, in separate target directories with Rust `-C target-cpu=M68020`, `M68030`, `M68040`, `M68060`, and `M68080`. All five outputs had the same SHA-256 `b071c6ed08f99dc08e7787c5b4f052f2689bf207ed4bf9ae3ece2a23e29159fc`.
- Full eight-group suite passed FS-UAE on matching 68020, 68030, 68040, and 68060 CPUs. The 68080-selected binary passed on FS-UAE 68060 compatibility mode. This verifies current compatibility but does not establish CPU-specific instruction selection, speed, or Apollo hardware behavior.

## Expanded `f32` math coverage

- `stdcheck` now exercises 33 named `f32` operations with runtime arguments, comparing results to previously checked `f64` behavior. Coverage includes trigonometric and hyperbolic functions, logarithms, exponentials, powers, roots, fused multiply-add, rounding, and Euclidean division. Separate checks cover `sin_cos`, NaN, infinity, and negative zero. The comparison rejects NaN results instead of allowing them through an ordered `>` check.
- Final 584,332-byte Rust/LLVM Hunk, mode `0755`, SHA-256 `b071c6ed08f99dc08e7787c5b4f052f2689bf207ed4bf9ae3ece2a23e29159fc`, passed all eight default groups in FS-UAE and [on Miggy1200](f32-expanded-miggy.png). Board returned to Shell without Guru. `NovusF32Final-20261129.iso` upload readback SHA-256 `a642823e8bd4fc7ebb638171099288cb884c87fb514c2b4bf96cb8e0c99dd23c`; ISO ejected.

## Floating-point boundary checks

- Added runtime-sourced positive and negative `powi`, rounding ties away from zero, negative-zero results from `ceil` and `trunc`, and domain/nonfinite behavior for `sin`, `sqrt`, `ln`, and `exp`, for both `f32` and `f64`. The `f32::powi` table case now uses base 3 instead of 1.
- The first 596,596-byte Hunk, SHA-256 `e575e0517c5148c9791385d2697cdc26dff1175011243ad69fb2c47572b19629`, passed all eight default groups in FS-UAE 68020 and [on Miggy1200](float-boundaries-miggy.png). Board returned to Shell without Guru. `NovusFloatBoundary-20261129.iso` upload readback SHA-256 `f7372e9eb735c918e030db6a32490f47674d274219cebd2d2de251c40a0f4067`; ISO ejected. Its five CPU-profile builds were byte-identical and passed matching FS-UAE 68020/30/40/60, with 68080 selection tested on 68060 compatibility mode.
- Review found constant `INFINITY` and zero inputs could fold before runtime. The final test derives them from command-line argument count. Its 596,588-byte Hunk, SHA-256 `8914943e79a4def7353bc44b17c23c76bd795cd8c2c0018d437d4079b221305b`, passed all eight groups in FS-UAE 68020 and [on Miggy1200](float-boundaries-final-miggy.png). Board returned to Shell without Guru. `NovusFloatBoundaryFinal-20261129.iso` upload readback SHA-256 `a2fca62dce0605bdcca6e6400c472c22e57ec7ad29d4344fda11643781b143a1`; ISO ejected.
- The final source also built with `-C target-cpu=M68030/M68040/M68060/M68080` in separate target directories. All five Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68030/68040/68060 configurations and the 68080-selected Hunk on FS-UAE 68060 compatibility mode. Real CPU-specific code generation and Apollo hardware remain unqualified.

## Invalid hard-link destination releases source lock

- A new `stdcheck` regression creates a file, calls `fs::hard_link` with a NUL-bearing destination, then removes the source. Before the fix, FS-UAE reported `FAIL fs: failed hard link left source locked: object is in use (os error 202)`. `sys::fs::amigaos::link` now validates the destination before locking the source; `readlink` likewise validates its name before locking its parent.
- Rebuilt the packaged Rust toolchain after changing its `std` source. The final 597,668-byte Rust/LLVM Hunk, SHA-256 `d80f6198f2df2eabe77213fa22e1560f1890ff6d9ac5e9881fd8770424feb055`, passed all eight groups in FS-UAE and [on Miggy1200](fs-lock-fix-miggy.png). Board returned to Shell without Guru. `NovusFsLockFix-20261129.iso` upload readback SHA-256 `d2f08eeb55fc031a459bc2e1dcc017c2fedc0957e4570086473009d9beb620df`; ISO ejected.
- Current CPU matrix: rebuilt this source with `-C target-cpu=M68020/M68030/M68040/M68060/M68080` in separate target directories. All five Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. CPU-specific tuning and real 68030/40/60/80 hardware remain unqualified.

## Expanded collections coverage

- `stdcheck` now exercises `HashMap::drain`, `HashSet::intersection`, `BTreeMap::{split_off, append, retain}`, wrapped `VecDeque::{make_contiguous, rotate_left, rotate_right, drain}`, and `BinaryHeap::into_sorted_vec` with runtime-built collections. Checks verify counts, contents, and sorted order, including the 200-entry B-tree case that previously exposed LLVM faults.
- Final 619,600-byte Hunk, SHA-256 `1e9bf5636bc63f00858d8756aef381486334941afc0ffd7a992fc709126dd776`, passed eight groups in FS-UAE 68020 and [on Miggy1200](collections-expanded-miggy.png). Board returned to Shell without Guru. `NovusCollectionsExpanded-20261129.iso` upload readback SHA-256 `e031c683fe839278fc35e47f9b8c9525bec64112245b2c22efa1dc8c4bb5e94d`; ISO ejected.
- Current CPU matrix: rebuilt same source with `-C target-cpu=M68020/M68030/M68040/M68060/M68080` in separate target directories. All five Hunks are byte-identical. Eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. CPU tuning and real 68030/40/60/80 hardware remain unqualified.

## Expanded child-command argument coverage

- `stdcheck` now checks `Command::arg` and `Command::args` with empty, semicolon, repeated-space, UTF-8, and wildcard-bearing arguments, alongside existing quoted arguments. A newline-bearing argument must return `InvalidInput` before launch.
- Final 620,400-byte Rust/LLVM Hunk, mode `0755`, SHA-256 `08dce8357a68489ebd5556ddb030e8fab9ec7c979e2f5869577ec014ba58e5a3`, passed focused `--mode=command` and all eight default groups in FS-UAE 68020. On Miggy1200, focused [`CD0:stdcheck --novus-command-check`](args-expanded-command-miggy.png) and full [`CD0:stdcheck one "two words"`](args-expanded-default-miggy.png) passed and returned to Shell without Guru. `NovusArgsExpanded-20261129.iso` upload readback SHA-256 `fbff69fc062130593cfd0833d1f4fa6dc18dd4e7fbe51764c84bfb67b2411010`; ISO ejected.
- Five CPU-selected Hunks are byte-identical. Full eight-group runs passed matching FS-UAE 68020/30/40/60 and the 68080-selected Hunk under 68060 compatibility. CPU-specific tuning and native 68030/40/60/80 runs remain unqualified.
