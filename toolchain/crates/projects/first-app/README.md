# {{PROJECT_NAME}} Workbench tool

This project builds a windowed AmigaOS application for 68020 or newer
machines. `src/main.rs` reads its title and size with
`#[derive(ReadArgs, ToolTypes)]`, opens Exec and Intuition through the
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
`{{PROJECT_NAME}}.info`, a tool icon whose tool types are the defaults:
`TITLE=My First Rust Amiga App`, `WIDTH=640`, `HEIGHT=256`. Copy both to the
same Amiga drawer and double-click the icon, or run the executable from a
Shell: `{{PROJECT_NAME}} "Hello" WIDTH 320`, or `{{PROJECT_NAME}} ?` for the
template. Window drawing and close-gadget
behavior passed on Miggy1200 before the program took arguments; Shell
arguments, tool types, and Workbench icon launch have FS-UAE coverage only.

## Customizing

Add a field to `Options` for each setting: it becomes a Shell argument and
an icon tool type. Workbench's Information window edits the tool types. Bad
arguments print the AmigaDOS error and exit with `RETURN_FAIL`. Change the
close gadget and other window options through `intuition.window(...)`.
Draw inside the `window.canvas(&graphics)` scope; edit the `Event` match to
handle more input. Keep the event loop active while the window should stay
open. `AmigaError` propagates opening and event failures through `?`.

For NDK functions without a safe facade method, use `amiga::sys` and the
function's documented safety contract. Workbench owns locks in its startup
message; do not unlock them yourself. See the
[`amiga` guide](../../amiga/src/guide.md) for owned resources, windows, and
raw NDK access.
