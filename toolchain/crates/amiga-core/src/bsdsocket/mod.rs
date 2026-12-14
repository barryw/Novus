//! IPv4 status, TCP streams, and UDP datagrams over `bsdsocket.library`.
//!
//! Open [`SocketLibrary`] inside an AmigaDOS worker process. [`TcpStream`] and
//! [`UdpSocket`] own their sockets and enforce deadlines across transfers.
//! [`SocketLibrary::ipv4_status`] checks local interfaces without contacting
//! a server; `Configured` means only an address is known.
//! Hostname lookup may block in `bsdsocket.library`; call from a worker, never
//! a GUI event loop. Socket calls follow the AmigaOS 68k `bsdsocket.library` ABI.

mod amiga;
pub use amiga::{Ipv4Status, SocketError, SocketLibrary, TcpStream, UdpSocket};
