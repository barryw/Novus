#![forbid(unsafe_code)]

use amiga::args::{ReadArgs, ToolTypes};
use amiga::commodities::{Broker, BrokerError, Event};
use std::ffi::CString;
use std::process;

/// Settings from the icon's tool types, or from the Shell as `CX_PRIORITY=5`.
/// `build.sh --commodity` writes the defaults into the icon.
#[derive(ReadArgs, ToolTypes)]
struct Settings {
    /// The broker's place in the Commodities list; 0 is normal.
    #[arg(name = "CX_PRIORITY", keyword, default = 0)]
    priority: i32,
}

fn main() -> Result<(), BrokerError> {
    let settings: Settings = amiga::args::from_shell_or_icon().unwrap_or_else(|error| {
        eprintln!("{error}");
        process::exit(amiga::RETURN_FAIL);
    });
    let name = CString::new(env!("CARGO_PKG_NAME")).expect("Cargo package name has no NUL");
    let priority = settings.priority.clamp(-128, 127) as i8;
    let broker = Broker::with_priority(&name, c"Rust commodity", c"Minimal commodity broker", priority)?;
    while !matches!(broker.next_event(), Event::Kill | Event::CtrlC) {
        // Optional: match Broker::next_event() to process commodity events.
        // The broker unregisters when dropped; add your own cleanup before return.
    }
    Ok(())
}
