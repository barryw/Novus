# {{PROJECT_NAME}} shared library

`src/lib.rs` defines a resident Exec library with `#[amiga_library]` and
public `#[export]` functions. Application source can use
`#![forbid(unsafe_code)]`. Exports become Exec vectors in declaration order:
first at LVO -30, next at -36, and so on. Arguments and results are
`i8/u8/i16/u16/i32/u32`, plus `*mut u8` (C `APTR`) for a writable byte buffer;
a function may also return nothing. Dereferencing a pointer needs explicit
unsafe code in a lower layer. Arguments pass in
`D0`, `D1`, ... unless `#[export(d0, a0)]` names their registers (`d0`-`d7`,
`a0`-`a5`); results return in `D0`. `#[export(private)]` keeps a function out
of the C headers.

`#[amiga_library]` uses Cargo package name plus `.library`, version 1, and
revision 0. Override any field with `name = "..."`, `version = N`, or
`revision = N`. A panic or broken library returns all one bits from integer
exports by default. Use `#[export(panic_value = N)]` for an API-specific failure
code, especially when zero means success. Void exports return zero.

By default all openers share one library base. With
`per_opener = State`, each `OpenLibrary` gets its own base and a fresh
`State::default()`, dropped at `CloseLibrary`; an export whose first parameter
is `&mut State` or `&State` receives the caller's state.

Build from the Novus repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py library {{PROJECT_NAME}}
```

Output in `toolchain/crates/target/m68020-unknown-amigaos/release/`:

| File | Destination |
| --- | --- |
| `{{PROJECT_NAME}}.library` | `LIBS:` |
| `{{PROJECT_NAME}}-dev/FD/{{PROJECT_NAME}}_lib.fd` | your FD directory |
| `{{PROJECT_NAME}}-dev/SFD/{{PROJECT_NAME}}_lib.sfd` | your SFD directory |
| `{{PROJECT_NAME}}-dev/Include_H/{clib,proto,inline}/` | your include path |
| `{{PROJECT_NAME}}-dev/{{PROJECT_NAME}}.lvo` | this project directory, when you publish |

C programs include `<proto/{{PROJECT_NAME}}.h>`, which selects GCC/Clang or
vbcc inline calls; the library base variable is named in that header. C
function names are the Rust names in `CamelCase`. The starter exports
`Value()` at LVO -30, returning 42. A library is a resident module, not a
Shell command.

## Changing a published library

Clients compile each function's LVO into their code: -30 for the first
export, -36 for the next, after Open, Close, Expunge, and a reserved vector at
-6 to -24.

- Add new functions only at the end, and raise `version` so clients can ask
  `OpenLibrary` for the version that has them.
- Never reorder, remove, or insert in the middle, and never change a published
  function's arguments, registers, or result. A changed function is a new
  function at the end. To retire one, keep its slot: a stub that returns an
  error, marked `#[export(private)]`.
- A public base structure only grows at the end.

The LVO lock enforces this. When you publish, copy
`{{PROJECT_NAME}}-dev/{{PROJECT_NAME}}.lvo` into this directory, beside
`Cargo.toml`, and commit it. From then on, moving, removing, inserting
before, or changing a locked function is a compile error that names the
function and the fix. After adding functions at the end, copy the new lock
over the old one. A deliberate break needs a new library name; never edit
the lock to allow one.

## Full control

For custom vectors or a custom base, use `amiga_core::resident::LibraryHooks`
and `amiga_core::export_library!` with a project-local `resident-llvm.s`.
This lower layer permits unsafe calls and explicit lifecycle control. The
builder rejects legacy `resident.s`; port it to LLVM assembly first. The
commented trait in `src/lib.rs` lists every lifecycle hook. To use it,
replace the macro module, remove `#![forbid(unsafe_code)]`, and add
`amiga-core` (with `default-features = false, features = ["resident"]`) and
`amiga-sys` path dependencies to `Cargo.toml`.

`toolchain/smoke/test-resident-llvm.py --vamos` checks `OpenLibrary`, vector
calls, and `CloseLibrary`. `toolchain/smoke/test-library-c-caller.py` builds
a C client of the generated headers for an emulator or Amiga.
