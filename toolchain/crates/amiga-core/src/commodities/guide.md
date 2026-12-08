
# Commodities broker

Use [`Broker`] for a Workbench commodity that Exchange can enable, disable,
and kill. The broker owns its Commodities registration and Exec message port;
both are released when the value drops. Broker names are unique and visible
in Exchange. Pass short NUL-terminated names, titles, and descriptions.

```rust,no_run
use amiga_core::commodities::{Broker, Event};

fn main() -> Result<(), amiga_core::commodities::BrokerError> {
    let broker = Broker::open(c"Example", c"Rust example", c"Minimal commodity")?;
    loop {
        match broker.next_event() {
            Event::Kill | Event::CtrlC => break,
            Event::Command(_) => {},
        }
    }
    Ok(())
}
```

Install executable beside its `.info` icon in `WBStartup:` for automatic
startup, or launch it from a Shell. `next_event` replies to Commodities
messages before returning and applies Exchange enable/disable commands to
the broker. The current wrapper has no object-graph API for filters or
hotkeys; implement those with raw `amiga_sys::commodities` calls and their
full lifetime rules, or extend this wrapper. The minimal template only
registers a broker. It does not intercept input.
