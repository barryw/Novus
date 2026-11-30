# Upstream sources

Novus Rust and LLVM sources descend from these revisions. They include Amiga target and linker changes, so they are not unchanged upstream imports. They do not yet have separate fork repositories.

| Path | Repository | Commit |
| --- | --- | --- |
| `toolchain/rust` | `rust-lang/rust` | `6905905bb7727fd0f9223f5fdc9ad4e62236d5a2` |
| `toolchain/rust/src/llvm-project` | `rust-lang/llvm-project` | `08ec928a5bd1866f4008c8ad216166ca685fd380` |
| `toolchain/rust/library/backtrace` | `rust-lang/backtrace-rs` | `d902726a1dcdc1e1c66f73d1162181b5423c645b` |
| `toolchain/rust/src/tools/cargo` | `rust-lang/cargo` | `f93c676e3e7ab1aee08dc95d869700f6b99a1a20` |

Each project keeps its original license files. Other upstream submodules are not needed for the Amiga toolchain and are not included.

This is an intended independent fork. Local source and patches are present; a remote LLVM fork and clean provenance commits are still release work.
