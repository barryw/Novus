# {{PROJECT_NAME}} DOS handler

This project builds an AmigaDOS packet handler process for 68020 or newer
machines. `amiga_core::handler::serve` waits for `ACTION_STARTUP`, connects the
DOS node to its process port, replies, dispatches later packets to your
closure, and handles `ACTION_DIE`. The starter rejects every ordinary action
with `ERROR_ACTION_NOT_KNOWN`. It is a protocol stub, not a filesystem.

## Build and load

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py handler {{PROJECT_NAME}}
```

The output is `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.handler`.
Install it as `L:{{PROJECT_NAME}}` and refer to that path in a DOS mount
entry. Use `--handler` for every build: normal executable startup could
mistake the first DOS packet for a Workbench launch message. Do not run the
handler from a Shell. Test with disposable media while adding filesystem
actions. `toolchain/smoke/test-exec-probes-fsuae.py` checks startup,
unsupported action, and stop without mounting a volume.

## Implementing packet actions

Replace `serve(|_| ...)` in `src/main.rs` with a match on `request.action`:

```rust
serve(|request| match request.action {
    // Handle a documented ACTION_* packet here. Arguments are raw words.
    _ => (0, t::ERROR_ACTION_NOT_KNOWN as i32),
})
```

Return `(dp_Res1, dp_Res2)` for every action. `serve` replies after the
callback returns, so do not call `ReplyPkt` yourself. Some arguments are
BCPL pointers and others are machine pointers; decode them by that action's
NDK contract, validate memory before dereferencing, and keep referenced
objects alive through the reply. Handle locks, files, volume state, and
outstanding requests before treating this as a filesystem. `serve` accepts
`ACTION_DIE` unconditionally; a real filesystem that must reject it while
handles remain open needs an extended packet loop. See the
[`amiga_core::handler` guide](../../amiga-core/src/handler/guide.md).
