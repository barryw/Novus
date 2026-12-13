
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

| Need | Where |
| --- | --- |
| Windows, drawing, DOS, ReAction, layout, shared imports | `amiga` |
| Shell arguments and icon tool types into a struct | [`args`] |
| Raw NDK functions, types, and constants | [`amiga-sys`](../amiga_sys/index.html), also [`sys`] |
| DOS handles, arguments, output, device I/O | [`amiga-core`](../amiga_core/index.html) |
| Portable settings I/O and AmigaDOS adapter | [`amiga_core::fileops`] |
| ReAction gadgets and ownership | [`amiga_core::reaction`] |
| Commodities broker lifecycle | [`commodities`] |
| Disk discovery, liveness, and block I/O | [`amiga_core::blockdev`] |
| RDB parsing and edits | [`amiga_core::rdb`] |
| Hunk image inspection | [`amiga_core::hunk`] |
| Temporary DOS mounts | [`amiga_core::mount`] |
| TCP sockets through any compatible `bsdsocket.library`, including Miggy1200 lwIP | [`amiga_core::bsdsocket`] |
| Read-only NFSv3 export discovery | [`amiga_core::nfs`] |
| Compact `no_std` startup | the `compact` feature and [`init`] (`amiga_core::runtime`) |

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

## Arguments and tool types

Derive [`ReadArgs`](trait@args::ReadArgs) to read the Shell command line with dos.library
`ReadArgs`, and [`ToolTypes`](trait@args::ToolTypes) to read the program's icon. Each field is
an option: `String`, `Option<String>`, `i32`, `Option<i32>`, `bool`,
`Vec<String>` or `Vec<i32>`. Mistakes in the struct are compile errors.

```rust,no_run
use amiga::prelude::*;

#[derive(ReadArgs, ToolTypes)]
struct Options {
    title: Option<String>,            // TITLE
    #[arg(keyword, default = 640)]
    width: i32,                       // WIDTH/N/K, WIDTH=640 in the icon
    quiet: bool,                      // QUIET/S, QUIET=NO in the icon
}

fn main() {
    match amiga::args::from_shell_or_icon::<Options>() {
        Ok(options) => println!("{}", options.width),
        Err(error) => eprintln!("{error}"),  // for example "WIDTH: bad number"
    }
}
```

From a Shell the command line is read; `?` shows the template. From
Workbench the icon's tool types are read; `ReadArgs::read_args` alone sees an
empty command line there. `build.sh --workbench` and `--commodity` write each
`ToolTypes` struct's defaults into the program's `.info`. Copy the program
and its `.info` into one drawer.

For console secrets, `Dos::read_secret_line(&mut buffer)` requires an
interactive console, masks printable ASCII input, rejects overflow, and
restores cooked CON mode on exit. Erase the returned bytes after use. For
polling commands, `Exec::take_ctrl_c()` reads and clears the task's Ctrl-C
signal.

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

Small command-line tools can use the `compact` feature without pulling in
`std`. Disable default features, enable `compact`, and use [`compact_main!`]
for a safe entry point that initializes the compact runtime. For example:

```rust,ignore
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

fn run() -> i32 {
    let Some(dos) = amiga::Dos::startup() else { return 20 };
    dos.print(b"Hello, Amiga!\n");
    0
}

amiga::compact_main!(run());
```

Use `std` when its APIs are needed; `compact` is an opt-in size profile.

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
