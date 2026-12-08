
# DOS handler packet loop

Use [`serve`] in a program installed under `L:` and started by a DOS mount
entry. It receives the startup packet, connects the mount's `DosList` node
to its process port, replies, and dispatches later packets to a Rust callback.
It handles `ACTION_DIE` and returns when DOS asks the handler to stop.

```rust,no_run
use amiga_core::handler::serve;
use amiga_sys::types as t;

fn main() -> Result<(), amiga_core::handler::HandlerError> {
    serve(|request| {
        match request.action {
            // Add supported ACTION_* operations here.
            _ => (0, t::ERROR_ACTION_NOT_KNOWN as i32),
        }
    })
}
```

The seven arguments in [`Request`] are raw packet words. Some encode BPTRs or
buffers; inspect the NDK contract for each action and validate pointers before
dereferencing. The stub returns `ERROR_ACTION_NOT_KNOWN` for every ordinary
request, so it is not a usable filesystem. Mount it only on a disposable
test volume while implementing its packet protocol.
