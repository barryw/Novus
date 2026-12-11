
# Compact program startup

Standard programs use the fork's `std` startup and do not use this module.
Compact `no_std` programs enable the `runtime` feature of `amiga-core`. Its
allocator gives back every heap block when the program ends, however it
ends; [`init`] installs that cleanup early and is otherwise optional. Prefer the `amiga` crate's
`compact` feature and `amiga::init()` for application code.

```rust,no_run
#![no_std]
#![no_main]

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    amiga_core::runtime::init();
    0
}
```

[`register_cleanup`] accepts one function pointer for process-exit cleanup.
It runs before tracked heap blocks are released, including after a panic.
Do not register a callback that depends on resources already closed elsewhere.

`init` is idempotent; the first allocation does the same. `register_cleanup` replaces any prior callback; register
one top-level cleanup routine if several resources need release. This runtime
provides a tracked allocator and a panic handler for compact programs. On a
panic it writes a fixed message to standard output when DOS is available,
then exits with AmigaDOS failure code 20. Allocations requiring alignment
above eight bytes fail; use the standard runtime if your program needs them.
