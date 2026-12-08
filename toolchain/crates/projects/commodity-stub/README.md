# {{PROJECT_NAME}} commodity

This project builds an AmigaOS Commodities broker. `src/main.rs` registers a
unique name based on its Cargo package at the priority its `CX_PRIORITY` tool
type gives (`#[derive(ToolTypes)]`; from a Shell, `CX_PRIORITY=5`), activates
the broker, then waits for Exchange Kill or Ctrl-C. `amiga_core::commodities::Broker` owns the message port,
registration, replies, and cleanup. Exchange enable/disable commands are
applied by the wrapper. The stub has no hotkey or filter and does not consume
input events.

## Build and run

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py commodity {{PROJECT_NAME}}
```

The build writes `{{PROJECT_NAME}}.info` with the tool type `CX_PRIORITY=0`.
Copy the executable and `{{PROJECT_NAME}}.info` to `WBStartup:` for automatic
launch, or run it from a Shell and press Ctrl-C to stop. Exchange can send
Kill. AmigaOS must provide `commodities.library` version 37 or newer;
the ROM-only FS-UAE test boot does not include it. LLVM artifact still needs
a full OS registration and cleanup test.

## Customizing

Change broker title and description in `Broker::with_priority`. A commodity
with a window adds `CX_POPKEY` and `CX_POPUP` fields to `Settings`, as
`#[arg(name = "CX_POPKEY", default = "ctrl alt h")] popkey: String`; the
build writes them into the icon too. Handle other
`Event::Command(id)` results inside the loop for application-specific
commands. Keep the `Broker` value alive until your program exits; dropping
it removes the broker and its port. The wrapper currently has no safe
object-graph builder for filters and hotkeys. Implement those through raw
`amiga_sys::commodities` calls with their lifetime rules, or extend the
shared wrapper. See the
[`amiga_core::commodities` guide](../../amiga-core/src/commodities/guide.md).
