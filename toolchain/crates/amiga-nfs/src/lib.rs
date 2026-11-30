//! NFSv3 export discovery protocol for Amiga applications.
//!
//! [`decode_exports`] accepts one complete MOUNT3 `EXPORT` RPC reply. It
//! validates every field before returning paths, so malformed server replies
//! cannot leave a partial share list in application state. Network transport
//! belongs to the caller.
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

#[cfg(target_arch = "m68k")]
mod discover;
#[cfg(target_arch = "m68k")]
pub use discover::{DiscoverError, discover};

use alloc::{string::String, vec::Vec};

/// Maximum accepted TCP RPC record size, in bytes.
pub const RPC_LIMIT: usize = 65_536;
/// Maximum number of export paths returned to a caller.
pub const EXPORT_LIMIT: usize = 64;
/// Maximum export path length including its terminating NUL in a DOSDriver.
pub const EXPORT_PATH: usize = 256;

/// Valid export paths from one server reply.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exports {
    /// Unique paths accepted by the Amiga NFS handler's Startup tokenizer.
    pub paths: Vec<String>,
    /// Paths rejected by validation or dropped after [`EXPORT_LIMIT`].
    pub skipped: usize,
}

/// A truncated, malformed, rejected, or oversized RPC reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidReply;

/// Machine name cannot be represented in an AUTH_SYS RPC credential.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidMachine;

fn push_word(bytes: &mut Vec<u8>, value: u32) { bytes.extend_from_slice(&value.to_be_bytes()); }

fn push_opaque(bytes: &mut Vec<u8>, value: &[u8]) {
    push_word(bytes, value.len() as u32);
    bytes.extend_from_slice(value);
    bytes.resize((bytes.len() + 3) & !3, 0);
}

fn auth_call(xid: u32, program: u32, version: u32, procedure: u32,
    uid: u32, gid: u32, machine: &str) -> Result<Vec<u8>, InvalidMachine> {
    if machine.is_empty() || machine.len() > 255
        || !machine.bytes().all(|byte| byte.is_ascii_graphic() && byte != b'"') {
        return Err(InvalidMachine);
    }
    let mut auth = Vec::with_capacity(32 + machine.len());
    push_word(&mut auth, 0); // Stamp.
    push_opaque(&mut auth, machine.as_bytes());
    for value in [uid, gid, 0] { push_word(&mut auth, value); }
    let mut query = Vec::with_capacity(40 + auth.len());
    for value in [xid, 0, 2, program, version, procedure, 1, auth.len() as u32] {
        push_word(&mut query, value);
    }
    query.extend_from_slice(&auth);
    for value in [0, 0] { push_word(&mut query, value); } // AUTH_NULL verifier.
    Ok(query)
}

/// Build portmapper v2 `GETPORT` query for MOUNT3 over TCP.
///
/// `machine` names the caller in AUTH_SYS credentials; it need not match an
/// Amiga device name. The TCP transport adds its record marker separately.
pub fn portmap_query(xid: u32, uid: u32, gid: u32, machine: &str) -> Result<Vec<u8>, InvalidMachine> {
    let mut query = auth_call(xid, 100_000, 2, 3, uid, gid, machine)?;
    for value in [100_005, 3, 6, 0] { push_word(&mut query, value); }
    Ok(query)
}

/// Build MOUNT3 `EXPORT` query for advertised export paths.
pub fn export_query(xid: u32, uid: u32, gid: u32, machine: &str) -> Result<Vec<u8>, InvalidMachine> {
    auth_call(xid, 100_005, 3, 5, uid, gid, machine)
}

struct Decoder<'a> { bytes: &'a [u8] }

impl<'a> Decoder<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], InvalidReply> {
        let bytes = self.bytes.get(..len).ok_or(InvalidReply)?;
        self.bytes = &self.bytes[len..];
        Ok(bytes)
    }

    fn word(&mut self) -> Result<u32, InvalidReply> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| InvalidReply)?))
    }

    fn boolean(&mut self) -> Result<bool, InvalidReply> {
        match self.word()? { 0 => Ok(false), 1 => Ok(true), _ => Err(InvalidReply) }
    }

    fn opaque(&mut self) -> Result<&'a [u8], InvalidReply> {
        let len = self.word()? as usize;
        let padded = len.checked_add((4 - (len & 3)) & 3).ok_or(InvalidReply)?;
        Ok(&self.take(padded)?[..len])
    }

    fn accepted(&mut self, xid: u32) -> Result<(), InvalidReply> {
        if self.word()? != xid || self.word()? != 1 || self.word()? != 0 { return Err(InvalidReply); }
        self.word()?; // Verifier flavor.
        if self.opaque()?.len() > 400 || self.word()? != 0 { return Err(InvalidReply); }
        Ok(())
    }
}

/// Decode portmapper's accepted `GETPORT` reply.
///
/// Returns port only when reply advertises a nonzero TCP port and contains no
/// extra data. Wrong transaction IDs or RPC rejections return [`InvalidReply`].
pub fn decode_port(reply: &[u8], xid: u32) -> Result<u16, InvalidReply> {
    if reply.len() > RPC_LIMIT { return Err(InvalidReply); }
    let mut decoder = Decoder { bytes: reply };
    decoder.accepted(xid)?;
    let port = decoder.word()?;
    if !decoder.bytes.is_empty() { return Err(InvalidReply); }
    u16::try_from(port).ok().filter(|port| *port != 0).ok_or(InvalidReply)
}

fn usable(path: &[u8]) -> Option<&str> {
    if path.is_empty() || path.len() >= EXPORT_PATH || path[0] != b'/'
        || path.iter().any(|byte| *byte <= 32 || *byte == 127 || matches!(byte, b'"' | b'*' | b'\\')) {
        return None;
    }
    core::str::from_utf8(path).ok()
}

/// Decode one accepted MOUNT3 `EXPORT` RPC reply for `xid`.
///
/// Rejects malformed framing, nonzero RPC accept status, trailing bytes, and
/// replies over 64 KiB. Export paths must fit a DOSDriver Startup string and
/// UTF-8; unsupported paths are counted in [`Exports::skipped`]. Duplicate
/// paths appear once. Network transport must supply one complete RPC record
/// without its four-byte TCP record markers.
///
/// ```
/// use amiga_nfs::decode_exports;
/// let reply = [0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0, 0,
///              0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
///              0, 0, 0, 0];
/// assert!(decode_exports(&reply, 7).unwrap().paths.is_empty());
/// ```
pub fn decode_exports(reply: &[u8], xid: u32) -> Result<Exports, InvalidReply> {
    if reply.len() > RPC_LIMIT { return Err(InvalidReply); }
    let mut decoder = Decoder { bytes: reply };
    decoder.accepted(xid)?;
    let mut exports = Exports::default();
    while decoder.boolean()? {
        let path = decoder.opaque()?;
        if let Some(path) = usable(path) {
            if !exports.paths.iter().any(|saved| saved == path) {
                if exports.paths.len() < EXPORT_LIMIT { exports.paths.push(String::from(path)); }
                else { exports.skipped += 1; }
            }
        } else { exports.skipped += 1; }
        while decoder.boolean()? {
            if decoder.opaque()?.len() > 255 { return Err(InvalidReply); }
        }
    }
    if !decoder.bytes.is_empty() { return Err(InvalidReply); }
    Ok(exports)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn word(bytes: &mut Vec<u8>, n: u32) { bytes.extend_from_slice(&n.to_be_bytes()); }
    fn opaque(bytes: &mut Vec<u8>, value: &[u8]) {
        word(bytes, value.len() as u32);
        bytes.extend_from_slice(value);
        bytes.resize((bytes.len() + 3) & !3, 0);
    }
    fn header() -> Vec<u8> {
        let mut bytes = Vec::new();
        for word_value in [123, 1, 0, 0, 0, 0] { word(&mut bytes, word_value); }
        bytes
    }
    fn export(bytes: &mut Vec<u8>, path: &[u8], groups: &[&[u8]]) {
        word(bytes, 1);
        opaque(bytes, path);
        for group in groups { word(bytes, 1); opaque(bytes, group); }
        word(bytes, 0);
    }
    fn finish(bytes: &mut Vec<u8>) { word(bytes, 0); }

    #[test]
    fn accepts_exports_and_rejects_partial_or_wrong_rpc_reply() {
        let mut reply = header();
        export(&mut reply, b"/mnt/array1/Software", &[b"192.168.1.0/24"]);
        export(&mut reply, b"/Documents", &[]);
        finish(&mut reply);
        let exports = decode_exports(&reply, 123).unwrap();
        assert_eq!(exports.paths, ["/mnt/array1/Software", "/Documents"]);
        for len in 0..reply.len() { assert_eq!(decode_exports(&reply[..len], 123), Err(InvalidReply)); }
        assert_eq!(decode_exports(&reply, 124), Err(InvalidReply));
        reply.push(0);
        assert_eq!(decode_exports(&reply, 123), Err(InvalidReply));
    }

    #[test]
    fn rejects_malformed_fields_without_partial_results() {
        let mut reply = header();
        export(&mut reply, b"/valid", &[]);
        finish(&mut reply);
        for (offset, value) in [(7, 0), (11, 1), (23, 5), (27, 2)] {
            let old = reply[offset];
            reply[offset] = value;
            assert_eq!(decode_exports(&reply, 123), Err(InvalidReply));
            reply[offset] = old;
        }
        reply[28..32].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(decode_exports(&reply, 123), Err(InvalidReply));
    }

    #[test]
    fn filters_paths_deduplicates_and_bounds_results() {
        let mut reply = header();
        for _ in 0..3 { export(&mut reply, b"/same", &[]); }
        for bad in [b"relative".as_slice(), b"/with space", b"/with\"quote", b"/with*star", b"/with\\slash"] {
            export(&mut reply, bad, &[]);
        }
        export(&mut reply, &([b'/'].into_iter().chain(core::iter::repeat(b'a').take(255)).collect::<Vec<_>>()), &[]);
        export(&mut reply, b"/valid", &[]);
        for index in 0..70 {
            let path = std::format!("/share{index}");
            export(&mut reply, path.as_bytes(), &[]);
        }
        finish(&mut reply);
        let exports = decode_exports(&reply, 123).unwrap();
        assert_eq!(exports.paths.len(), EXPORT_LIMIT);
        assert_eq!(exports.paths[0], "/same");
        assert_eq!(exports.paths[1], "/valid");
        assert_eq!(exports.skipped, 14);
    }

    #[test]
    fn rejects_invalid_group_boolean_and_oversize_reply() {
        let mut reply = header();
        export(&mut reply, b"/valid", &[]);
        finish(&mut reply);
        let last_word = reply.len() - 4;
        reply[last_word..].copy_from_slice(&2u32.to_be_bytes());
        assert_eq!(decode_exports(&reply, 123), Err(InvalidReply));
        assert_eq!(decode_exports(&std::vec![0; RPC_LIMIT + 1], 123), Err(InvalidReply));
    }

    #[test]
    fn builds_auth_sys_queries_and_checks_portmapper_reply() {
        let portmap = portmap_query(123, 1000, 1000, "Miggy1200").unwrap();
        assert_eq!(portmap.len(), 88);
        assert_eq!(&portmap[..24], &[0,0,0,123, 0,0,0,0, 0,0,0,2,
            0,1,134,160, 0,0,0,2, 0,0,0,3]);
        assert_eq!(&portmap[72..], &[0,1,134,165, 0,0,0,3, 0,0,0,6, 0,0,0,0]);
        let export = export_query(124, 1000, 1000, "Miggy1200").unwrap();
        assert_eq!(export.len(), 72);
        assert_eq!(&export[12..24], &[0,1,134,165, 0,0,0,3, 0,0,0,5]);
        assert_eq!(portmap_query(0, 0, 0, ""), Err(InvalidMachine));
        let mut reply = header();
        word(&mut reply, 2049);
        assert_eq!(decode_port(&reply, 123), Ok(2049));
        assert_eq!(decode_port(&reply, 124), Err(InvalidReply));
        reply[24..28].fill(0);
        assert_eq!(decode_port(&reply, 123), Err(InvalidReply));
        reply[24..28].copy_from_slice(&2049u32.to_be_bytes());
        reply.push(0);
        assert_eq!(decode_port(&reply, 123), Err(InvalidReply));
    }
}
