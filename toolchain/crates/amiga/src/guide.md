
# Start here

Create a project from the repository root, then build it from `crates/`:

```text
./new-project.sh cli hello-amiga
./new-project.sh workbench my-window
cd crates
./build.sh hello-amiga
./build.sh --workbench my-window
```

Set `AMIGA_NDK` to your NDK 3.2R4 directory first. The build writes native
executables to `crates/target/m68020-unknown-amigaos/release/`; `--workbench`
also writes a matching `.info` tool icon. Standard programs can use
`println!`, `eprintln!`, and `std::env::args()` in Shell and Workbench launch
modes. CLI and Workbench are the supported project templates; resident
libraries, devices, and DOS handlers need linker support that is still pending.

## Which crate?

| Need | Crate |
| --- | --- |
| Windows, drawing, DOS, ReAction, shared imports | `amiga` |
| Raw NDK functions, types, and constants | [`amiga-sys`](../amiga_sys/index.html) |
| DOS handles, arguments, output, device I/O | [`amiga-core`](../amiga_core/index.html) |
| Portable settings I/O and AmigaDOS adapter | [`amiga-fileops`](../amiga_fileops/index.html) |
| ReAction gadgets and ownership | [`amiga-reaction`](../amiga_reaction/index.html) |
| Commodities broker lifecycle | [`amiga-commodities`](../amiga_commodities/index.html) |
| Disk discovery, liveness, and block I/O | [`amiga-blockdev`](../amiga_blockdev/index.html) |
| RDB parsing and edits | [`amiga-rdb`](../amiga_rdb/index.html) |
| Hunk image inspection | [`amiga-hunk`](../amiga_hunk/index.html) |
| Temporary DOS mounts | [`amiga-mount`](../amiga_mount/index.html) |
| TCP sockets through any compatible `bsdsocket.library`, including Miggy1200 lwIP | `amiga-bsdsocket` |
| Read-only NFSv3 export discovery | `amiga-nfs` |
| Compact `no_std` startup | [`amiga-runtime`](../amiga_runtime/index.html) |

## Window example

This is the workspace's `first-app` example. `Exec`, `Graphics`, `Intuition`,
and `Window` keep Amiga library and window lifetimes tied together. A window
and any private fallback screen close when dropped.

```rust,no_run
use amiga::prelude::*;

fn main() -> Result<(), AmigaError> {
    let exec = Exec::attach()?;
    let graphics = Graphics::open(&exec)?;
    let intuition = Intuition::open(&exec)?;
    let mut window = intuition.window("My First Rust Amiga App")
        .size(640, 256)
        .close_gadget(true)
        .open()?;

    {
        let mut canvas = window.canvas(&graphics);
        canvas.set_pen(2);
        canvas.line(10, 10, 200, 100);
        canvas.rect(30, 30, 120, 80);
    }

    while let Some(event) = window.wait_event()? {
        if matches!(event, Event::CloseRequested) { break; }
    }
    Ok(())
}
```

`Exec::attach` requires AmigaOS 2.04 or newer. ReAction needs its class
libraries and AmigaOS 3.2; see [`Reaction`] for class requirements. For chip
RAM, use [`mem::Memory::CHIP`] with `Vec::with_capacity_in` or another
allocator-aware container. For unwrapped NDK calls, use [`sys`] and borrow
the library base with `raw()`. Raw pointers remain valid only while their
owning Rust handle is alive.

## Input and drawing

Enable only the input classes the program handles. `close_gadget(true)`
delivers [`Event::CloseRequested`]; `keyboard(true)` delivers vanilla key
bytes; `mouse(true)` delivers select-button presses. `wait_event()` blocks
until an enabled event arrives and returns `None` on Ctrl-C. Mouse coordinates
are relative to the window interior, so they match [`Canvas`] coordinates.
The mutable canvas borrow ends before the next event wait:

```rust,no_run
use amiga::prelude::*;

fn run() -> Result<(), AmigaError> {
    let exec = Exec::attach()?;
    let graphics = Graphics::open(&exec)?;
    let intuition = Intuition::open(&exec)?;
    let mut window = intuition.window("Draw here")
        .size(320, 200).close_gadget(true).keyboard(true).mouse(true)
        .screen_fallback(true).open()?;

    while let Some(event) = window.wait_event()? {
        match event {
            Event::CloseRequested | Event::Key(b'q') => break,
            Event::MouseDown { x, y } => window.canvas(&graphics).rect(x, y, 8, 8),
            _ => {}
        }
    }
    Ok(())
}
```

`screen_fallback(true)` may open a private HiRes screen when the public screen
rejects the window. Drop the window before dropping `Graphics` or `Intuition`;
Rust enforces these borrows. Drawing uses the screen's active pens and font;
`Canvas::text` takes bytes in that font's encoding, not UTF-8 text.

## Runtime hardware checks

`std::thread::available_parallelism()` reports usable parallelism, not CPU
model. Query installed Amiga hardware through safe `amiga` handles:

```rust,no_run
use amiga::prelude::*;

fn run() -> Result<(), AmigaError> {
    let exec = Exec::attach()?;
    println!("Exec reports {:?} and {:?}", exec.cpu_class(), exec.fpu_class());
    let chip_bytes = Memory::CHIP.available_bytes();
    let largest_chip_block = Memory::CHIP.largest_available_block();
    let graphics = Graphics::open(&exec)?;
    let native_chipset = graphics.chipset(); // OCS, ECS, AGA, or unknown
    let rtg_modes = graphics.rtg_modes_available();
    println!("{chip_bytes} chip bytes free; largest block {largest_chip_block}; {native_chipset:?}; RTG modes: {rtg_modes}");
    Ok(())
}
```

Exec's CPU class does not distinguish Apollo 68080 from compatible 68060.
Exec may report a lower CPU class than the installed processor.
Do not use the reported class alone to enable CPU-specific instructions: a
68060 can be reported as a 68040, but some 68040 instructions trap on 68060.
FPU detection does not change compiled floating-point ABI. RTG detection
queries registered, available display modes; `false` does not rule out a card
whose driver has not registered modes. These values are runtime snapshots.

## Library and raw NDK interop

Use `amiga::prelude::*` for common handles, then import raw names from
`amiga::sys` when a wrapper does not expose an operation. A `raw()` result is
borrowed: do not close its library or window, store the pointer beyond its
owner, or hand it to code that assumes ownership. Raw NDK functions keep their
NDK safety requirements. [`Dos::startup`] uses the DOS library opened by
program startup; [`Dos::open`] opens a separate owned handle.

## Program version

Call [`version_cookie!`] once from `main` to make AmigaOS `Version` recognize
an optimized program. It embeds the package version from `Cargo.toml`, so
update that file when releasing a new version:

```rust,no_run
fn main() {
    amiga::version_cookie!("My Amiga tool", "26.11.2026");
    amiga::init();
    // Run the application.
}
```
