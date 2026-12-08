use alloc::vec::Vec;
use crate::bsdsocket::{SocketError, SocketLibrary, TcpStream};
use crate::Dos;
use core::ffi::CStr;

use super::{Exports, RPC_LIMIT, decode_exports, decode_port, export_query, portmap_query};

/// Failure during read-only NFSv3 export discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoverError {
    /// Server name contains a path, whitespace, or unsupported byte.
    InvalidServer,
    /// Not enough memory for bounded RPC reply.
    NoMemory,
    /// `bsdsocket.library`, DNS, or TCP connection failed.
    Network(SocketError),
    /// Portmapper did not return an accepted MOUNT3 TCP port.
    PortmapperReply,
    /// TCP record had too many fragments or exceeded 64 KiB.
    RecordLimit,
    /// Mount daemon did not return a valid export list.
    ExportReply,
}

fn exchange(socket: &SocketLibrary<'_>, server: &CStr, port: u16,
    reserved: bool, query: &[u8], reply: &mut Vec<u8>) -> Result<(), DiscoverError> {
    let stream: TcpStream<'_> = socket.connect(server, port, reserved, 400).map_err(DiscoverError::Network)?;
    let marker = (0x8000_0000u32 | query.len() as u32).to_be_bytes();
    stream.write_all(&marker).map_err(DiscoverError::Network)?;
    stream.write_all(query).map_err(DiscoverError::Network)?;
    reply.clear();
    for _ in 0..512 {
        let mut marker = [0; 4];
        stream.read_exact(&mut marker).map_err(DiscoverError::Network)?;
        let marker = u32::from_be_bytes(marker);
        let size = (marker & 0x7fff_ffff) as usize;
        let new_len = reply.len().checked_add(size).filter(|len| *len <= RPC_LIMIT)
            .ok_or(DiscoverError::RecordLimit)?;
        let start = reply.len();
        reply.resize(new_len, 0);
        stream.read_exact(&mut reply[start..]).map_err(DiscoverError::Network)?;
        if marker & 0x8000_0000 != 0 { return Ok(()); }
    }
    Err(DiscoverError::RecordLimit)
}

/// Find NFSv3 exports advertised by `server` without opening any share.
///
/// Queries `portmapper_port` (normally 111) for MOUNT3 TCP, then asks mountd
/// for exports. Each TCP exchange has one 8-second deadline including connect
/// and fragmented transfer. `reserved` binds a source port between 512 and
/// 1023. Call from a worker: `bsdsocket.library` hostname lookup can block.
///
/// ```ignore
/// let dos = amiga_core::Dos::open(47).unwrap();
/// let shares = amiga_core::nfs::discover(&dos, c"nas.local", 111, 1000, 1000, true, "Amiga")?;
/// for path in shares.paths { let _ = path; }
/// ```
pub fn discover(dos: &Dos, server: &CStr, portmapper_port: u16,
    uid: u32, gid: u32, reserved: bool, machine: &str) -> Result<Exports, DiscoverError> {
    let server_bytes = server.to_bytes();
    if server_bytes.is_empty() || server_bytes.len() >= 128 || portmapper_port == 0
        || server_bytes.iter().any(|byte| *byte <= 32 || matches!(byte, b'"' | b'*' | b'\\' | b'/' | b':')) {
        return Err(DiscoverError::InvalidServer);
    }
    let socket = SocketLibrary::open(dos).map_err(DiscoverError::Network)?;
    let mut reply = Vec::new();
    reply.try_reserve_exact(RPC_LIMIT).map_err(|_| DiscoverError::NoMemory)?;
    let xid = socket.ticks();
    let query = portmap_query(xid, uid, gid, machine).map_err(|_| DiscoverError::InvalidServer)?;
    exchange(&socket, server, portmapper_port, reserved, &query, &mut reply)?;
    let mount_port = decode_port(&reply, xid).map_err(|_| DiscoverError::PortmapperReply)?;
    let query = export_query(xid.wrapping_add(1), uid, gid, machine)
        .map_err(|_| DiscoverError::InvalidServer)?;
    exchange(&socket, server, mount_port, reserved, &query, &mut reply)?;
    decode_exports(&reply, xid.wrapping_add(1)).map_err(|_| DiscoverError::ExportReply)
}
