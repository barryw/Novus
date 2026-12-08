use amiga_core::commodities::{Broker, Event};
use std::ffi::CString;

fn main() -> Result<(), amiga_core::commodities::BrokerError> {
    let name = CString::new(env!("CARGO_PKG_NAME")).expect("Cargo package name has no NUL");
    let broker = Broker::open(&name, c"Rust commodity", c"Minimal commodity broker")?;
    while !matches!(broker.next_event(), Event::Kill | Event::CtrlC) {
        // Optional: match Broker::next_event() to process commodity events.
        // The broker unregisters when dropped; add your own cleanup before return.
    }
    Ok(())
}
