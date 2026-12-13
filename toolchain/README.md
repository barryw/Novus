# Novus Rust toolchain

`rust/` contains the Novus Rust fork and its patched LLVM source. Exact upstream revisions are recorded in `UPSTREAM.md`. `amiga-link/` is the matching Amiga Hunk linker driver.

Product requirements and current gates are in [`docs/novus-prd.md`](../docs/novus-prd.md) and [`PRD_COVERAGE.md`](PRD_COVERAGE.md). `crates/` and `tools/ndkgen/` contain the SDK source; no NDK files are included.

CPU support and its limits are tracked in [`CPU_PROFILES.md`](CPU_PROFILES.md).
Select Rust CPU codegen with, for example,
`CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS='-C target-cpu=M68040'`
when invoking a project builder. The builder preserves this flag while adding
its cache fingerprint; CPU-specific performance gains remain unproven.
FS-UAE CPU profiles are in [`smoke/fsuae-profiles`](smoke/fsuae-profiles); set
`NOVUS_CPU=68030`, `68040`, or `68060` when running `smoke/test-cli-fsuae.py`.
Project type build status is tracked in [`PROJECT_TYPES.md`](PROJECT_TYPES.md).

`llvm-m68k.patch` records selected M68k backend changes relative to the upstream import, with paths relative to the LLVM project root. The full patched LLVM source, including `llvm-amiga-hunk`, is under `rust/src/llvm-project`. A separate GitHub LLVM fork remains to be created.

Each host builds two separate binary trees: `dist/<host>/llvm` and `dist/<host>/rust`. Run both commands natively on macOS, Linux, and Windows:

```sh
python3 toolchain/build-toolchain.py llvm
python3 toolchain/build-toolchain.py rust
```

LLVM build includes native host backend, M68k backend, Clang, and LLD. Rust build uses installed forked LLVM through `llvm-config`. Outputs are per-host; no host binary is reused on another OS. Windows requires Python, CMake, Ninja, and MSVC build environment. Rust bootstrap still downloads pinned stage-0 components.

macOS arm64 and Linux x86_64 host builds and M68k link smokes pass. Windows remains untested. `llvm-amiga-hunk` emits a separate BSS hunk when relocations permit; PC-relative references into BSS keep one contiguous CODE hunk so linked addresses stay valid.
AmigaDOS aligns each Hunk to eight bytes. `amiga-link` moves the data sections
that need more into a data Hunk of their own, with room after them, and
startup moves that data up to its alignment and corrects the addresses of it
before running Rust. This preserves Rust's alignment contract for
over-aligned constants and statics; nothing else is copied. Code aligned
beyond eight bytes is a link error.
Running the Rust build again replaces the previous host output after a complete staged copy. The packaged Rust tree includes its own `library/` source for `-Z build-std`; it does not depend on an absolute link back to this checkout. Rebuild the Rust component after editing forked stdlib sources. Project builders reject a packaged source copy that differs from the fork.
The forked Cargo trims paths in release builds by default (RFC 3127 `trim-paths = "object"`): programs name std's sources `/rustc/...`, dependencies outside the workspace `/cargo/deps/...` and workspace sources by relative path, never the build machine's directories. Compiler diagnostics keep real paths. Set `trim-paths = "none"` in a profile to keep them.

Validate LLVM assembler, M68k linker, and Hunk writer on a host build:

```sh
python3 toolchain/smoke/test-llvm-link.py toolchain/dist/<host>/llvm/bin
python3 toolchain/smoke/test-rust-link.py
python3 toolchain/smoke/test-clang-interop.py toolchain/dist/<host>/llvm/bin
python3 toolchain/smoke/test-cpu-profiles.py toolchain/dist/<host>/llvm/bin
```

Add `--vamos` to each smoke command when vamos is installed to execute generated Hunk binaries at 68020.

After building `stdcheck`, test UTC conversion with a locally installed AmigaOS `locale.library`:

```sh
NOVUS_LOCALE_LIBRARY=/path/to/locale.library python3 toolchain/smoke/test-cli-fsuae.py --package=stdcheck
```

The smoke checks AmigaDOS `DateStamp`, locale offset, and host Unix time. Bare FS-UAE without this library tests GMT fallback only.

`toolchain/smoke` also holds a Rust `std` sample. Pinned nightly Cargo and
Rust stage-0 remain bootstrap dependencies.
`smoke/upstream-std-tests` is a standalone Cargo manifest for upstream `std`
path, time, synchronization, thread-local, environment, numeric, error,
thread, process spawning, pipe subprocess, directory-creation, and generic language/library integration tests. Build it with
the target Rust compiler, linker, `NOVUS_LLVM_BIN`, and `-Z build-std`; run
resulting Hunks through `smoke/test-upstream-fsuae.py`. It avoids compiling a
second `core` crate, which occurs with `cargo test -p std -Z build-std`.
After changing `toolchain/rust/library`, rebuild the Rust distribution and use
a fresh `CARGO_TARGET_DIR` for qualification: Cargo does not reliably invalidate
cached `-Z build-std` artifacts when the installed `rust-src` copy changes.
For long `coretests` runs, `test-upstream-fsuae.py --list-all` prints selected
case names; `--isolate --from-test NAME --through-test NAME --reboot-every N`
replays an exact inclusive range across disposable boots.
The `pipe_subprocess` test needs AmigaOS Queue-Handler mounted as `PIPE:`.
Pass `--queue-handler-root=/path/to/AmigaOS-disk` to the FS-UAE runner; it
copies `C/Mount` and `L/Queue-Handler` into the disposable test drive and
mounts `PIPE:` using the documented Queue-Handler mountlist entry. If the root
also has `C/Echo` and `C/CD`, the runner copies them for upstream
`std::process` tests. Full `std` unit runs require these commands in the root.
For internal `std` unit tests, run this from `toolchain/rust`, replacing the
host triple for Linux. Rebuild the host linker so it matches current source.

```sh
NOVUS_ROOT="$(cd .. && pwd)"
NOVUS_HOST=aarch64-apple-darwin
export NOVUS_LLVM_BIN="$NOVUS_ROOT/dist/$NOVUS_HOST/llvm/bin"
"$NOVUS_ROOT/dist/$NOVUS_HOST/rust/bin/cargo" build --release --target "$NOVUS_HOST" \
  --manifest-path "$NOVUS_ROOT/amiga-link/Cargo.toml"
python3 x.py --config "$NOVUS_ROOT/build/$NOVUS_HOST/rust-bootstrap.toml" \
  test library/std --stage 1 --target m68020-unknown-amigaos --warnings warn \
  --set "target.m68020-unknown-amigaos.cc=$NOVUS_LLVM_BIN/clang" \
  --set "target.m68020-unknown-amigaos.ar=$NOVUS_LLVM_BIN/llvm-ar" \
  --set "target.m68020-unknown-amigaos.linker=$NOVUS_ROOT/amiga-link/target/$NOVUS_HOST/release/amiga-link"
```

This produces a test Hunk under `rust/build/<host>/stage1-std/` for
`test-upstream-fsuae.py`. `x.py` then reports a host execution error because
the Hunk runs on AmigaOS; confirm that linking succeeded before using it.
Use `test library/core` in the same command to rebuild `coretests` after
compiler changes; do not rerun an older Hunk when qualifying a backend fix.
Always pass the generated config: default bootstrap LLVM may be stale and has
produced incorrect M68k byte loads.
The internal unit harness links two `std` copies, so sequential tests in one
process can fail on thread-local access. Pass `--isolate` to the FS-UAE runner
to launch each unit test in a fresh Amiga process. Use `--reboot-every=1` if a
test leaves a task running after its result is printed. FS-UAE's
`bsdsocket.library` emulation is enabled by default. Set `NOVUS_BSDSOCKET` to
stage a real library in the disposable `Libs:` directory. For
`smoke/test-cli-fsuae.py`, `--mode=network-absent` disables both providers to
check the missing-library error path. Standalone integration tests and
`threadcheck` use one runtime.
Use `test-upstream-fsuae.py --list-ignored` to print tests ignored by the
fresh target Hunk; the ordinary `--list` reports the total count.
For long CPU-independent unit suites, `test-upstream-fsuae.py --cpu=68020
--cpu-speed=max` keeps 68020 instruction selection while uncapping the
emulated clock. Omit the override to retain FS-UAE's profile default; use
`--cpu-speed=real` for timing tests.
The runner's `--timeout` is an idle limit: full-suite output or an isolated
test completion resets it, so a long active suite does not need a large
absolute timeout.
`--warp` removes FS-UAE's frame throttle and keeps the cycle-exact 68020
core: `coretests` takes about 18 minutes instead of two hours. FS-UAE
sometimes stalls on its directory drive, with or without Novus code on it, so
the runner boots again from a stalled test and fails only if the same test
stalls twice; look for `stalled at` lines in its output.
Rust threads get a 256 KiB stack unless `RUST_MIN_STACK` is set.
`--min-stack BYTES` sets that variable in the test
Shell; the portable SIMD suite needs `--min-stack 1000000`.
Doctests run in three passes because rustdoc starts one process per example.
Set `NOVUS_DOCTEST_DIR` to an empty directory and
`CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUNNER="python3 $NOVUS_ROOT/smoke/doctest-fsuae.py"`,
and `RUSTDOCFLAGS="-Zunstable-options --merge-doctests=no"` (the runner matches
Hunks by content, and merged doctest binaries are not reproducible), then: run
the `x.py` command above with `test library/std library/core library/alloc --doc`
and `NOVUS_DOCTEST_MODE=collect`; run `python3 smoke/doctest-fsuae.py run`, which
executes every collected Hunk in FS-UAE, 100 per boot; run `x.py` again with
`NOVUS_DOCTEST_MODE=replay` to get rustdoc's report from the recorded results.
To build a program with inline FPU instructions for 68040/68060, add
`-Ctarget-cpu=M68040 -Ctarget-feature=+inline-fpu` to
`CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS` and use a separate
`CARGO_TARGET_DIR`; see [`CPU_PROFILES.md`](CPU_PROFILES.md#inline-fpu-code-6804068060).
Miggy1200's network ADF installs a 68020 `bsdsocket.library` with its matching
`miggy1200netdev.device` and stack startup. Installing that library alone in
FS-UAE leaves its hardware driver unavailable; use FS-UAE's socket provider
there. Novus programs open whichever compatible provider is installed and
report `Unsupported` when none is present.
Rust `std` startup and `amiga-link` now use LLVM MC, LLD, and `llvm-amiga-hunk`.
Build imported project starters with `build-executable-llvm.py` for Shell,
Workbench, commodity, and handler projects, or `build-resident-llvm.py` for
library, device, BOOPSI, datatype, and ROM projects. Both commands need
`AMIGA_NDK` and packaged host Rust/LLVM trees. `new-project.sh` scaffolds all
nine kinds. `crates/build.sh` and `crates/build-resident.sh` also dispatch to
the LLVM builders. For source outside Novus, pass `--project-dir /path/to/crate`
to either builder. Both apply the Novus size and panic-abort profile and write
output to the Novus target directory. Forked Cargo tracks `-Z build-std` source files in its
dep-info, so direct Cargo builds rebuild after packaged stdlib edits. Project
builders also fingerprint packaged library sources and host tools into Cargo
flags so cached binaries rebuild after toolchain edits. Builds retain host-only `.sym`
files for crash report symbolization. Native lifecycle status
and remaining gates are in [`PROJECT_TYPES.md`](PROJECT_TYPES.md).
`#[amiga_library]` also emits `NAME-dev/Rust/NAME.rs` raw Rust client calls;
wrap pointer contracts in a safe client crate before use by applications.

Documentation. The packaged toolchain includes `rustdoc`. For the SDK crates,
`cargo doc -p amiga-sys --no-deps` in `crates/` (with `RUSTDOC` set to the
packaged `rustdoc`) builds the pages; every NDK vector carries its Autodoc.
For `std`, `x.py doc library/std --stage 1 --target m68020-unknown-amigaos`
in `rust/` with the bootstrap configuration `build-toolchain.py` writes; it
reports 65 unresolved links, all to items of other systems.
`smoke/test-ndk-typecheck.py` compiles every example in the `amiga-sys`
documentation for the target; none is run there, since that needs an Amiga.

Editor support. The packaged toolchain includes `rust-analyzer` and the
server that expands procedural macros for it (`libexec/`). Point the editor's
rust-analyzer server path at `dist/<host>/rust/bin/rust-analyzer` and start
the editor with that `bin` directory first in `PATH`, `RUSTC` set to its
`rustc`, and `AMIGA_NDK` set, as for a build. Checked with the analyzer's
batch commands (`rust-analyzer diagnostics .`, `analysis-stats .`) on
`showcase/zmachine`: `std` for the target, the generated `amiga-sys`
bindings and the program resolve with no false errors. Not checked: any
particular editor. The analyzer reports one false error in
`tools/ndkgen/src/lib.rs` (a `Vec<String>` comparison the compiler accepts).

Generating `amiga-sys` needs no `rustfmt`: bindings are formatted in-process.

Programs are not pure. Their statics, std's arguments among them, keep what
a run left, so one loaded copy runs once: a second start from the same
segments, as `Resident ... ADD FORCE` would give, prints `Novus: this
program is not pure; load it again to run it again` and ends with code 20.
A DOS handler's image likewise runs one handler: a second unit started from
it, as partitions that share one `FileSystem.resource` entry are, refuses
`ACTION_STARTUP` with `ERROR_OBJECT_IN_USE`.

Stacks. The main thread and spawned threads get 256 KiB each;
`-C link-arg=--stack=BYTES` sets the main thread's and
`std::thread::Builder::stack_size` a thread's. AmigaOS has no guard pages, so
Rust code checks the stack itself: a function that calls another function, or
needs 512 bytes or more, first asks `__amiga_stack_probe` whether its frame
fits the running task's stack. If not, the program prints
`*** Stack overflow: a function needs N bytes of stack and M are free` with a
crash report and exits with code 20, before anything is written outside the
stack. The check is on in every profile. It costs about 2% in size and, in
the crate benchmarks, 12% in time overall: nothing in tight loops, 10-30% in
call-heavy code such as `serde_json` and `regex`, and up to 64% for an
uncontended `Mutex` lock.

Every link writes `<program>.stack` beside `<program>.sym`: the main stack
size and the 20 largest frames by function. The link fails if one frame alone
is as large as the main stack. The report gives frame sizes, not the depth of
a call chain; recursion is caught only when the program runs.

To strip the check once a program's limits are known, add to its
`.cargo/config.toml` either, for every build:

```toml
[target.m68020-unknown-amigaos]
rustflags = ["-Ctarget-feature=-stack-check"]
```

or, for release builds only:

```toml
[unstable]
profile-rustflags = true

[profile.release]
rustflags = ["-Ctarget-feature=-stack-check"]
```

`std` is compiled with the same flags, so this strips it there too, and the
report then lists no functions. Not checked in any build: C and assembly code,
dynamically sized stack allocations, and code that runs on a stack other than
its task's own. Outside a `std` program (libraries, devices, hooks called on
another task) a failed check raises TRAPV with nothing to catch it, which
AmigaOS shows as a Software Failure.
