# {{PROJECT_NAME}} shared library

`src/lib.rs` defines a resident Exec library with `#[amiga_library]` and
public `#[export]` functions. Application source can use
`#![forbid(unsafe_code)]`. Exports become Exec vectors in declaration order:
first at LVO -30, next at -36, and so on. Up to two integer arguments pass in
`D0` and `D1`; results return in `D0`. Keep export order and signatures stable
after clients depend on them. Current ABI supports `i8/u8/i16/u16/i32/u32`
and up to two arguments per export.

Build from the Novus repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py library {{PROJECT_NAME}}
```

Output: `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.library`.
Install in `LIBS:`; clients use Exec `OpenLibrary`, call vectors, then
`CloseLibrary`. The starter exports `value()` at LVO -30 and returns 42.
Library is a resident module, not a Shell executable.

Default lifecycle accepts loading and opening, maintains open count and
delayed expunge, and frees the base after last close. For custom base state,
per-open resources, or raw vectors, use `amiga_core::resident::LibraryHooks` and
`amiga_core::export_library!` with a project-local `resident-llvm.s`.
This lower layer permits unsafe calls and explicit lifecycle control. Builder
rejects legacy `resident.s`; port it to LLVM assembly first.
The commented trait in `src/lib.rs` lists every lifecycle hook. To use it,
replace the macro module, remove `#![forbid(unsafe_code)]`, and add
`amiga-core` (with `default-features = false, features = ["resident"]`) and
`amiga-sys` path dependencies to `Cargo.toml`.

`toolchain/smoke/test-resident-llvm.py --vamos` checks native `OpenLibrary`,
vector calls, and `CloseLibrary`. Full SDK header/FD generation and real 68k
hardware tests remain release gates.
