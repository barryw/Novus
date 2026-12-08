# {{PROJECT_NAME}} Shell command

This project builds a native AmigaOS Shell program for 68020 or newer
machines. `src/main.rs` starts with standard Rust `println!`; Amiga startup,
DOS stdout, heap setup, panic handling, and process exit live in the shared
runtime. Replace the line in `main` with your command's work.

## Build and run

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py cli {{PROJECT_NAME}}
```

The executable is `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}`.
Copy it to `C:` or another drawer, then run `{{PROJECT_NAME}}` from an Amiga
Shell. `std::env::args()` reads Shell arguments. `println!` writes to stdout;
use `eprintln!` for diagnostics. A program can return `Result` from `main`.

## Customizing

Start with `src/main.rs`. Add `amiga = { path = "../../amiga" }` under
`[dependencies]` in `Cargo.toml` when you need windows, DOS handles, or the
`amiga::sys` NDK escape hatch. For AmigaDOS-style arguments (`FROM/A,TO/K`),
derive `amiga::args::ReadArgs` on a struct and call `Options::read_args()`;
see the `amiga` guide. Add `amiga-core` for its native modules, such
as `amiga_core::rdb`, only when needed. The package name is set when this project is generated.

The same executable startup supports Workbench. If you want an icon, build
with `python3 toolchain/build-executable-llvm.py workbench {{PROJECT_NAME}}` and copy its `.info` file
beside the executable. Workbench arguments and output differ from a Shell;
use the Workbench starter for a windowed tool. `toolchain/smoke/test-cli-fsuae.py`
checks the imported starter command output under FS-UAE.
