//! IPv4 status and TCP connections over AmigaOS `bsdsocket.library`.
//!
//! Open [`SocketLibrary`] inside an AmigaDOS worker process. [`TcpStream`]
//! owns its socket and enforces one deadline across connect and transfers.
//! [`SocketLibrary::ipv4_status`] checks local interfaces without contacting
//! a server; `Configured` means only an address is known.
//! Hostname lookup may block in `bsdsocket.library`; call from a worker, never
//! a GUI event loop. Socket calls follow the AmigaOS 68k `bsdsocket.library` ABI.
#![no_std]
#![deny(missing_docs)]
#![feature(asm_experimental_arch)]

#[cfg(target_arch = "m68k")]
extern crate alloc;

#[cfg(target_arch = "m68k")]
mod amiga;
#[cfg(target_arch = "m68k")]
pub use amiga::{Ipv4Status, SocketError, SocketLibrary, TcpStream};
