# {{PROJECT_NAME}} BOOPSI class

This project builds a private `imageclass` subclass in a resident class
library. Shared `amiga_core::resident` code creates the class, installs its dispatcher,
returns the class pointer from LVO -30, and frees it during expunge. The Rust
starter answers custom method `0x80004d47` with `42` and forwards every other
method to `imageclass`. The default object can be created and disposed.

## Build and use

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py boopsi {{PROJECT_NAME}}
```

Copy `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.class` to `LIBS:`.
Open `"{{PROJECT_NAME}}.class"` with Exec `OpenLibrary` (minimum version 1),
call LVO -30 to obtain `IClass *`, then pass that pointer to `NewObjectA`.
Dispose every object before closing the library. The class is private:
`AddClass` and `NewObjectA` by class ID are not used. This avoids a global
class-name collision. See [`classprobe`](../../tests/classprobe/src/main.rs) for
the working client, including method call and disposal. Do not execute a class
library as a Shell program.

## Customize class behavior

Edit `src/lib.rs`. `ClassHooks::SUPERCLASS` selects a public superclass;
`imageclass` is the starter. `dispatch` receives live `IClass`, object, and
method pointers. Match `MethodID` for your methods and call
`amiga_core::resident::super_method` for methods you do not handle. Validate each
method packet and attribute pointer before dereferencing. For gadgets or
images, implement the superclass methods needed by your object; default
forwarding only supplies inherited behavior.

Optional `initialize`, `open`, `close`, and `expunge` hooks default to safe
no-ops or success. `src/lib.rs` includes a complete commented example that
opens `graphics.library` at class initialization, keeps its base in
`IClass.cl_UserData`, rejects an open without it, and closes it after expunge.
Shared code invokes `expunge` after rejected initialization too, so a stored
resource is released on either path. The default `close` hook is sufficient
when no resource belongs to each opener. The
class library base starts with the NDK `ClassLibrary` layout: `IClass *` at
offset 36. `ClassHooks::DEPENDENCY` can keep a superclass library open for the
class lifetime. Shared code always keeps `intuition.library` open. `FreeClass`
can refuse expunge while objects or subclasses exist; shared assembly then
leaves the resident loaded. Clients must keep their library handle open while
using its class or objects.

This is a `no_std` resident callback. No DOS process startup, global allocator,
or unwinding is available. `toolchain/smoke/test-resident-device-fsuae.py
--kind=boopsi` opens the class, creates an object, calls its Rust method, and
disposes it.

Reference: [Intuition MakeClass](https://developer.amigaos3.net/autodocs/intuition.library/MakeClass), [FreeClass](https://developer.amigaos3.net/autodocs/intuition.library/FreeClass).
