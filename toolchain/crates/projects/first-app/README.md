# {{PROJECT_NAME}} Workbench tool

This project builds a windowed AmigaOS application for 68020 or newer
machines. `src/main.rs` opens Exec and Intuition through the
`amiga` facade, then waits for the close gadget. Commented canvas code shows
optional drawing. Handles
close when their Rust owners drop. Shared executable startup handles Shell
and Workbench launch protocols; application code does not reply to
`WBStartup` manually.

## Build and run

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py workbench {{PROJECT_NAME}}
```

Outputs: `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}` and
`{{PROJECT_NAME}}.info`. Copy both to the same Amiga drawer and double-click
the icon, or run the executable from a Shell. Window drawing and close-gadget
behavior passed on Miggy1200; Workbench icon launch has FS-UAE coverage.

## Customizing

Change title, dimensions, and close gadget through `intuition.window(...)`.
Draw inside the `window.canvas(&graphics)` scope; edit the `Event` match to
handle more input. Keep the event loop active while the window should stay
open. `AmigaError` propagates opening and event failures through `?`.

For NDK functions without a safe facade method, use `amiga::sys` and the
function's documented safety contract. Workbench owns locks in its startup
message; do not unlock them yourself. See the
[`amiga` guide](../../amiga/src/guide.md) for owned resources, windows, and
raw NDK access.
