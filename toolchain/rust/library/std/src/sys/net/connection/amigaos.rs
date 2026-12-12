use crate::ffi::CString;
use crate::fmt;
use crate::io::{self, BorrowedCursor, ErrorKind, IoSlice, IoSliceMut};
use crate::collections::VecDeque;
use crate::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, SocketAddrV4, ToSocketAddrs};
use crate::sync::mpsc;
use crate::sync::{Arc, Mutex};
use crate::sys::net::connection::each_addr;
use crate::sys::pal::held::Held;
use crate::sys::pal::syscall::{self as sys, addr};
use crate::time::{Duration, Instant};

const AF_INET: u32 = 2;
const SOCK_STREAM: u32 = 1;
const SOCK_DGRAM: u32 = 2;
const SOL_SOCKET: u32 = 0xffff;
const SO_ERROR: u32 = 0x1007;
const SO_LINGER: u32 = 0x80;
const SO_RCVTIMEO: u32 = 0x1006;
const SO_SNDTIMEO: u32 = 0x1005;
const MSG_PEEK: u32 = 2;
const FIONBIO: u32 = 0x8004_667e;
const EAGAIN: i32 = 35;
const EINPROGRESS: i32 = 36;
const EISCONN: i32 = 56;
const SIGBREAKF_CTRL_C: u32 = 1 << 12;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SockAddrIn {
    len: u8,
    family: u8,
    port: u16,
    address: u32,
    zero: [u8; 8],
}

impl SockAddrIn {
    fn from_addr(address: &SocketAddr) -> io::Result<Self> {
        let SocketAddr::V4(address) = address else { return unsupported_ipv6() };
        Ok(Self {
            len: 16,
            family: AF_INET as u8,
            port: address.port().to_be(),
            address: u32::from_ne_bytes(address.ip().octets()),
            zero: [0; 8],
        })
    }

    fn into_addr(self) -> io::Result<SocketAddr> {
        if self.family != AF_INET as u8 {
            return Err(io::Error::new(ErrorKind::InvalidData, "invalid IPv4 socket address"));
        }
        Ok(SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::from(self.address.to_ne_bytes()),
            u16::from_be(self.port),
        )))
    }
}

#[repr(C)]
struct HostEnt {
    name: *const u8,
    aliases: *const *const u8,
    address_type: i32,
    address_length: i32,
    addresses: *const *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TimeVal {
    seconds: i32,
    micros: i32,
}

#[repr(C)]
struct Linger {
    enabled: i32,
    seconds: i32,
}

fn unsupported_ipv6<T>() -> io::Result<T> {
    Err(io::Error::new(ErrorKind::Unsupported, "IPv6 is unavailable on this socket stack"))
}

fn socket_error(code: i32) -> io::Error {
    // NDK Roadshow errno.h uses BSD socket error numbers, not AmigaDOS IoErr values.
    let kind = match code {
        4 => ErrorKind::Interrupted,
        32 | 58 => ErrorKind::BrokenPipe,
        35 => ErrorKind::WouldBlock,
        42 | 45 => ErrorKind::Unsupported,
        48 => ErrorKind::AddrInUse,
        49 => ErrorKind::AddrNotAvailable,
        50 => ErrorKind::NetworkDown,
        51 => ErrorKind::NetworkUnreachable,
        52 | 54 => ErrorKind::ConnectionReset,
        53 => ErrorKind::ConnectionAborted,
        57 => ErrorKind::NotConnected,
        60 => ErrorKind::TimedOut,
        61 => ErrorKind::ConnectionRefused,
        64 | 65 => ErrorKind::HostUnreachable,
        _ => ErrorKind::Other,
    };
    io::Error::new(kind, format!("bsdsocket error {code}"))
}

fn wait_retry(start: Instant, timeout: Option<Duration>) -> io::Result<()> {
    if unsafe { sys::set_signal(0, SIGBREAKF_CTRL_C) } & SIGBREAKF_CTRL_C != 0 {
        return Err(ErrorKind::Interrupted.into());
    }
    if timeout.is_some_and(|limit| start.elapsed() >= limit) {
        return Err(io::Error::new(ErrorKind::TimedOut, "socket operation timed out"));
    }
    crate::thread::sleep(Duration::from_millis(20));
    Ok(())
}

struct Base(u32);

impl Base {
    fn open() -> io::Result<Self> {
        let library = unsafe { sys::open_library(addr(c"bsdsocket.library".as_ptr()), 3) };
        if library == 0 {
            return Err(io::Error::new(ErrorKind::Unsupported, "bsdsocket.library is unavailable"));
        }
        Ok(Self(library))
    }

    fn error(&self) -> io::Error {
        socket_error(unsafe { self.call::<-162>(0, 0, 0, 0, 0, 0, 0, 0) } as i32)
    }

    // NDK bsdsocket_lib.sfd fixes these vector offsets and register assignments.
    #[inline]
    unsafe fn call<const LVO: i16>(
        &self, d0: u32, d1: u32, d2: u32, d3: u32,
        a0: u32, a1: u32, a2: u32, a3: u32,
    ) -> u32 {
        let result;
        unsafe {
            crate::arch::asm!(
                "move.l %a6, -(%sp)",
                "move.l {base}, %a6",
                "jsr ({lvo}, %a6)",
                "move.l (%sp)+, %a6",
                base = in(reg) self.0,
                lvo = const LVO,
                inlateout("d0") d0 => result,
                inlateout("d1") d1 => _,
                in("d2") d2, in("d3") d3,
                inlateout("a0") a0 => _,
                inlateout("a1") a1 => _,
                in("a2") a2, in("a3") a3,
            );
        }
        result
    }

    #[inline]
    unsafe fn invoke<const LVO: i16>(&self, d0: u32, d1: u32, d2: u32, d3: u32,
                                    a0: u32, a1: u32, a2: u32) -> i32 {
        unsafe { self.call::<LVO>(d0, d1, d2, d3, a0, a1, a2, 0) as i32 }
    }

    fn checked(&self, result: i32) -> io::Result<i32> {
        if result < 0 { Err(self.error()) } else { Ok(result) }
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        unsafe { sys::close_library(self.0) };
    }
}

pub fn gethostname() -> io::Result<crate::ffi::OsString> {
    let base = Base::open()?;
    let mut buffer = [0u8; 256];
    base.checked(unsafe { base.invoke::<-282>(buffer.len() as u32, 0, 0, 0, addr(buffer.as_mut_ptr()), 0, 0) })?;
    let end = buffer.iter().position(|&byte| byte == 0).ok_or(io::Error::from(ErrorKind::InvalidData))?;
    Ok(crate::sys::pal::from_native(&buffer[..end]))
}

struct State {
    parked: i32,
    kind: u32,
    nonblocking: bool,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
    /// The parked socket, listed while it is parked: a socket parked belongs
    /// to no task, so nothing else closes it if the program ends first.
    held: Held,
}

impl Drop for State {
    fn drop(&mut self) {
        self.held.release();
    }
}

/// Closes the socket of `KIND` parked as `id`.
fn close_parked<const KIND: u32>(id: u32) {
    if let Ok(base) = Base::open() {
        let fd = unsafe { base.invoke::<-144>(id, AF_INET, KIND, 0, 0, 0, 0) };
        if fd >= 0 { unsafe { base.invoke::<-120>(fd as u32, 0, 0, 0, 0, 0, 0) }; }
    }
}

/// What closes a parked socket of `kind`.
fn closer(kind: u32) -> unsafe fn(u32) {
    if kind == SOCK_STREAM { close_parked::<SOCK_STREAM> } else { close_parked::<SOCK_DGRAM> }
}

#[derive(Clone)]
struct Socket(Arc<Mutex<State>>);

impl Socket {
    fn new(kind: u32) -> io::Result<Self> {
        let socket = Self::unparked(kind);
        let base = Base::open()?;
        let fd = base.checked(unsafe { base.invoke::<-30>(AF_INET, kind, 0, 0, 0, 0, 0) })
            .map_err(|error| io::Error::new(error.kind(), format!("socket create: {error}")))?;
        socket.adopt(&base, fd)
    }

    /// State for a socket of `kind`, made before the socket, so that a
    /// socket that succeeds is parked and listed without an allocation.
    fn unparked(kind: u32) -> Self {
        Self(Arc::new(Mutex::new(State {
            parked: -1, kind, nonblocking: false, read_timeout: None, write_timeout: None, held: Held::new(),
        })))
    }

    /// Parks `fd`, open in `base`, as this socket.
    fn adopt(self, base: &Base, fd: i32) -> io::Result<Self> {
        let mut enabled = 1u32;
        let configured = base.checked(unsafe { base.invoke::<-114>(fd as u32, FIONBIO, 0, 0, addr(&raw mut enabled), 0, 0) });
        if let Err(error) = configured {
            unsafe { base.invoke::<-120>(fd as u32, 0, 0, 0, 0, 0, 0) };
            return Err(error);
        }
        let id = unsafe { base.invoke::<-150>(fd as u32, u32::MAX, 0, 0, 0, 0, 0) };
        let result = base.checked(id)
            .map_err(|error| io::Error::new(error.kind(), format!("socket park: {error}")));
        if result.is_err() { unsafe { base.invoke::<-120>(fd as u32, 0, 0, 0, 0, 0, 0) }; }
        self.park(result?);
        Ok(self)
    }

    /// Records that the socket is parked as `id`, and lists it.
    fn park(&self, id: i32) {
        let mut state = self.0.lock().unwrap();
        let kind = state.kind;
        state.parked = id;
        // SAFETY: the state is in the Arc, where it stays; it is not listed
        // while it is not parked.
        unsafe { state.held.list(id as u32, closer(kind)) };
    }

    fn with<T>(&self, operation: impl FnOnce(&Base, i32) -> io::Result<T>) -> io::Result<T> {
        let base = Base::open()?;
        let mut state = self.0.lock().unwrap();
        if state.parked < 0 { return Err(io::Error::new(ErrorKind::NotConnected, "socket closed")); }
        let fd = base.checked(unsafe {
            base.invoke::<-144>(state.parked as u32, AF_INET, state.kind, 0, 0, 0, 0)
        }).map_err(|error| io::Error::new(error.kind(), format!("socket obtain: {error}")))?;
        state.parked = -1;
        // The socket is this task's base's until it is parked again.
        state.held.take();
        let result = operation(&base, fd);
        let kind = state.kind;
        state.parked = match base.checked(unsafe { base.invoke::<-150>(fd as u32, u32::MAX, 0, 0, 0, 0, 0) }) {
            Ok(id) => {
                // SAFETY: the state is in the Arc, where it stays.
                unsafe { state.held.list(id as u32, closer(kind)) };
                id
            }
            Err(error) => {
                unsafe { base.invoke::<-120>(fd as u32, 0, 0, 0, 0, 0, 0) };
                return Err(io::Error::new(error.kind(), format!("socket repark: {error}")));
            }
        };
        result
    }

    fn address(&self, peer: bool) -> io::Result<SocketAddr> {
        self.with(|base, fd| {
            let mut address = SockAddrIn::default();
            let mut length = 16u32;
            base.checked(unsafe {
                if peer {
                    base.invoke::<-108>(fd as u32, 0, 0, 0, addr(&raw mut address), addr(&raw mut length), 0)
                } else {
                    base.invoke::<-102>(fd as u32, 0, 0, 0, addr(&raw mut address), addr(&raw mut length), 0)
                }
            })?;
            if length < 16 { return Err(io::Error::new(ErrorKind::InvalidData, "short socket address")); }
            address.into_addr()
        })
    }

    fn option(&self, level: u32, name: u32) -> io::Result<i32> {
        self.with(|base, fd| {
            let mut value = 0i32;
            let mut length = 4u32;
            base.checked(unsafe { base.invoke::<-96>(fd as u32, level, name, 0, addr(&raw mut value), addr(&raw mut length), 0) })?;
            if length != 4 { return Err(io::Error::new(ErrorKind::InvalidData, "invalid socket option size")); }
            Ok(value)
        })
    }

    fn set_option(&self, level: u32, name: u32, value: i32) -> io::Result<()> {
        self.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-90>(fd as u32, level, name, 4, addr(&raw const value), 0, 0) })?;
            Ok(())
        })
    }

    fn linger(&self) -> io::Result<Option<Duration>> {
        self.with(|base, fd| {
            let mut value = Linger { enabled: 0, seconds: 0 };
            let mut length = core::mem::size_of::<Linger>() as u32;
            base.checked(unsafe { base.invoke::<-96>(fd as u32, SOL_SOCKET, SO_LINGER, 0,
                addr(&raw mut value), addr(&raw mut length), 0) })?;
            if length != core::mem::size_of::<Linger>() as u32 || value.seconds < 0 {
                return Err(io::Error::new(ErrorKind::InvalidData, "invalid socket linger value"));
            }
            Ok((value.enabled != 0).then(|| Duration::from_secs(value.seconds as u64)))
        })
    }

    fn set_linger(&self, duration: Option<Duration>) -> io::Result<()> {
        let seconds = duration.map_or(0, |value| value.as_secs().saturating_add(u64::from(value.subsec_nanos() > 0)));
        if seconds > i32::MAX as u64 {
            return Err(io::Error::new(ErrorKind::InvalidInput, "socket linger exceeds supported range"));
        }
        let value = Linger { enabled: i32::from(duration.is_some()), seconds: seconds as i32 };
        self.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-90>(fd as u32, SOL_SOCKET, SO_LINGER,
                core::mem::size_of::<Linger>() as u32, addr(&raw const value), 0, 0) })?;
            Ok(())
        })?;
        if self.linger()? != duration {
            if duration.is_some() { let _ = self.set_linger(None); }
            return Err(io::Error::new(ErrorKind::Unsupported, "socket stack does not preserve linger duration"));
        }
        Ok(())
    }

    fn byte_option(&self, level: u32, name: u32) -> io::Result<u8> {
        self.with(|base, fd| {
            let mut value = 0u8;
            let mut length = 1u32;
            base.checked(unsafe { base.invoke::<-96>(fd as u32, level, name, 0, addr(&raw mut value), addr(&raw mut length), 0) })?;
            if length != 1 { return Err(io::Error::new(ErrorKind::InvalidData, "invalid socket option size")); }
            Ok(value)
        })
    }

    fn set_byte_option(&self, level: u32, name: u32, value: u8) -> io::Result<()> {
        self.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-90>(fd as u32, level, name, 1, addr(&raw const value), 0, 0) })?;
            Ok(())
        })
    }

    fn membership(&self, option: u32, group: &Ipv4Addr, interface: &Ipv4Addr) -> io::Result<()> {
        let request = [u32::from_ne_bytes(group.octets()), u32::from_ne_bytes(interface.octets())];
        self.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-90>(fd as u32, 0, option, 8, addr(request.as_ptr()), 0, 0) })?;
            Ok(())
        })
    }

    fn set_nonblocking(&self, enabled: bool) -> io::Result<()> {
        self.0.lock().unwrap().nonblocking = enabled;
        Ok(())
    }

    fn set_timeout(&self, duration: Option<Duration>, option: u32) -> io::Result<()> {
        if duration == Some(Duration::ZERO) { return Err(io::Error::new(ErrorKind::InvalidInput, "zero timeout")); }
        let mut state = self.0.lock().unwrap();
        if option == SO_RCVTIMEO { state.read_timeout = duration; }
        else { state.write_timeout = duration; }
        Ok(())
    }

    fn timeout(&self, option: u32) -> io::Result<Option<Duration>> {
        let state = self.0.lock().unwrap();
        Ok(if option == SO_RCVTIMEO { state.read_timeout } else { state.write_timeout })
    }

    fn receive(&self, bytes: &mut [u8], flags: u32) -> io::Result<usize> {
        self.receive_raw(bytes.as_mut_ptr(), bytes.len(), flags)
    }

    fn receive_buf(&self, mut cursor: BorrowedCursor<'_, u8>) -> io::Result<()> {
        // SAFETY: recv writes only the returned byte count into the cursor's spare capacity.
        let buffer = unsafe { cursor.as_mut().as_mut_ptr().cast() };
        let count = self.receive_raw(buffer, cursor.capacity(), 0)?;
        unsafe { cursor.advance(count) };
        Ok(())
    }

    fn receive_raw(&self, buffer: *mut u8, capacity: usize, flags: u32) -> io::Result<usize> {
        let (nonblocking, timeout) = { let state = self.0.lock().unwrap(); (state.nonblocking, state.read_timeout) };
        let start = Instant::now();
        loop {
            let result = self.with(|base, fd| {
                let length = capacity.min(i32::MAX as usize) as u32;
                let count = base.checked(unsafe { base.invoke::<-78>(fd as u32, length, flags, 0, addr(buffer), 0, 0) })?;
                if count as u32 > length {
                    return Err(io::Error::new(ErrorKind::InvalidData, "socket read exceeded buffer"));
                }
                Ok(count as usize)
            });
            match result {
                Err(ref error) if error.kind() == ErrorKind::WouldBlock && !nonblocking => wait_retry(start, timeout)?,
                other => return other,
            }
        }
    }

    fn send(&self, bytes: &[u8]) -> io::Result<usize> {
        let (nonblocking, timeout) = { let state = self.0.lock().unwrap(); (state.nonblocking, state.write_timeout) };
        let start = Instant::now();
        loop {
            let result = self.with(|base, fd| {
                let length = bytes.len().min(i32::MAX as usize) as u32;
                base.checked(unsafe { base.invoke::<-66>(fd as u32, length, 0, 0, addr(bytes.as_ptr()), 0, 0) })
                    .map(|count| count as usize)
            });
            match result {
                Err(ref error) if error.kind() == ErrorKind::WouldBlock && !nonblocking => wait_retry(start, timeout)?,
                other => return other,
            }
        }
    }

    fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        let direction = match how { Shutdown::Read => 0, Shutdown::Write => 1, Shutdown::Both => 2 };
        self.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-84>(fd as u32, direction, 0, 0, 0, 0, 0) })?;
            Ok(())
        })
    }

    fn take_error(&self) -> io::Result<Option<io::Error>> {
        self.option(SOL_SOCKET, SO_ERROR).map(|code| (code != 0).then(|| socket_error(code)))
    }
}

pub struct TcpStream(Socket);

impl TcpStream {
    pub fn connect<A: ToSocketAddrs>(destination: A) -> io::Result<Self> {
        each_addr(destination, |address| {
            let native = SockAddrIn::from_addr(address)?;
            let socket = Socket::unparked(SOCK_STREAM);
            let base = Base::open()?;
            let fd = base.checked(unsafe { base.invoke::<-30>(AF_INET, SOCK_STREAM, 0, 0, 0, 0, 0) })?;
            let connected = base.checked(unsafe { base.invoke::<-54>(fd as u32, 16, 0, 0, addr(&raw const native), 0, 0) });
            if let Err(error) = connected {
                unsafe { base.invoke::<-120>(fd as u32, 0, 0, 0, 0, 0, 0) };
                return Err(error);
            }
            Ok(Self(socket.adopt(&base, fd)?))
        })
    }

    pub fn connect_timeout(address: &SocketAddr, timeout: Duration) -> io::Result<Self> {
        if timeout.is_zero() { return Err(io::Error::new(ErrorKind::InvalidInput, "zero timeout")); }
        let native = SockAddrIn::from_addr(address)?;
        let socket = Socket::new(SOCK_STREAM)?;
        socket.with(|base, fd| {
            let mut enabled = 1u32;
            base.checked(unsafe { base.invoke::<-114>(fd as u32, FIONBIO, 0, 0, addr(&raw mut enabled), 0, 0) })?;
            let connected = unsafe { base.invoke::<-54>(fd as u32, 16, 0, 0, addr(&raw const native), 0, 0) };
            if connected < 0 {
                let error = unsafe { base.invoke::<-162>(0, 0, 0, 0, 0, 0, 0) };
                if error != EINPROGRESS && error != EAGAIN && error != EISCONN {
                    return Err(socket_error(error));
                }
                if error != EISCONN {
                    let start = Instant::now();
                    let index = fd as usize / 32;
                    let nfds = fd.checked_add(1).ok_or(ErrorKind::InvalidData)? as u32;
                    let mut inline_bits = [0u32; 8];
                    let mut extra_bits = Vec::new();
                    let bits: &mut [u32] = if index < inline_bits.len() {
                        &mut inline_bits
                    } else {
                        extra_bits.try_reserve_exact(index + 1).map_err(|_| ErrorKind::OutOfMemory)?;
                        extra_bits.resize(index + 1, 0);
                        &mut extra_bits
                    };
                    loop {
                        let remaining = timeout.saturating_sub(start.elapsed());
                        if remaining.is_zero() {
                            return Err(io::Error::new(ErrorKind::TimedOut, "connection timed out"));
                        }
                        bits[index] = 1 << (fd as usize % 32);
                        let mut wait = TimeVal {
                            // shortcut: 30-second waits avoid socket stacks rejecting huge timeval values.
                            seconds: remaining.as_secs().min(30) as i32,
                            micros: (remaining.subsec_micros() + 999).min(999_999) as i32,
                        };
                        let mut signals = SIGBREAKF_CTRL_C;
                        let ready = unsafe { base.call::<-126>(
                            nfds, addr(&raw mut signals), 0, 0, 0, addr(bits.as_mut_ptr()), 0, addr(&raw mut wait),
                        ) } as i32;
                        if signals & SIGBREAKF_CTRL_C != 0 { return Err(ErrorKind::Interrupted.into()); }
                        if ready > 0 { break; }
                        if ready == 0 { continue; }
                        let error = base.error();
                        if error.kind() != ErrorKind::Interrupted { return Err(error); }
                    }
                    let mut pending = 0i32;
                    let mut length = 4u32;
                    base.checked(unsafe { base.invoke::<-96>(fd as u32, SOL_SOCKET, SO_ERROR, 0, addr(&raw mut pending), addr(&raw mut length), 0) })?;
                    if pending != 0 { return Err(socket_error(pending)); }
                }
            }
            Ok(())
        })?;
        Ok(Self(socket))
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> { self.0.set_timeout(timeout, SO_RCVTIMEO) }
    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> { self.0.set_timeout(timeout, SO_SNDTIMEO) }
    pub fn read_timeout(&self) -> io::Result<Option<Duration>> { self.0.timeout(SO_RCVTIMEO) }
    pub fn write_timeout(&self) -> io::Result<Option<Duration>> { self.0.timeout(SO_SNDTIMEO) }
    pub fn peek(&self, bytes: &mut [u8]) -> io::Result<usize> { self.0.receive(bytes, MSG_PEEK) }
    pub fn read(&self, bytes: &mut [u8]) -> io::Result<usize> { self.0.receive(bytes, 0) }
    pub fn read_buf(&self, cursor: BorrowedCursor<'_, u8>) -> io::Result<()> { self.0.receive_buf(cursor) }
    pub fn read_vectored(&self, buffers: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        io::default_read_vectored(|buffer| self.read(buffer), buffers)
    }
    pub fn is_read_vectored(&self) -> bool { false }
    pub fn write(&self, bytes: &[u8]) -> io::Result<usize> { self.0.send(bytes) }
    pub fn write_vectored(&self, buffers: &[IoSlice<'_>]) -> io::Result<usize> {
        io::default_write_vectored(|buffer| self.write(buffer), buffers)
    }
    pub fn is_write_vectored(&self) -> bool { false }
    pub fn peer_addr(&self) -> io::Result<SocketAddr> { self.0.address(true) }
    pub fn socket_addr(&self) -> io::Result<SocketAddr> { self.0.address(false) }
    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> { self.0.shutdown(how) }
    pub fn duplicate(&self) -> io::Result<Self> { Ok(Self(self.0.clone())) }
    pub fn set_keepalive(&self, value: bool) -> io::Result<()> { self.0.set_option(SOL_SOCKET, 8, value.into()) }
    pub fn keepalive(&self) -> io::Result<bool> { self.0.option(SOL_SOCKET, 8).map(|value| value != 0) }
    pub fn set_nodelay(&self, value: bool) -> io::Result<()> { self.0.set_option(6, 1, value.into()) }
    pub fn nodelay(&self) -> io::Result<bool> { self.0.option(6, 1).map(|value| value != 0) }
    pub fn set_ttl(&self, value: u32) -> io::Result<()> { self.0.set_option(0, 4, value as i32) }
    pub fn ttl(&self) -> io::Result<u32> { self.0.option(0, 4).map(|value| value as u32) }
    pub fn set_hop_limit_v6(&self, _: u8) -> io::Result<()> { unsupported_ipv6() }
    pub fn hop_limit_v6(&self) -> io::Result<u8> { unsupported_ipv6() }
    pub fn take_error(&self) -> io::Result<Option<io::Error>> { self.0.take_error() }
    pub fn set_nonblocking(&self, value: bool) -> io::Result<()> { self.0.set_nonblocking(value) }
    pub fn set_linger(&self, duration: Option<Duration>) -> io::Result<()> { self.0.set_linger(duration) }
    pub fn linger(&self) -> io::Result<Option<Duration>> { self.0.linger() }
}

impl fmt::Debug for TcpStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_struct("TcpStream").finish_non_exhaustive() }
}

enum ListenerCommand {
    Accept(mpsc::Sender<io::Result<(TcpStream, SocketAddr)>>),
    SetOption(u32, u32, i32, mpsc::Sender<io::Result<()>>),
    GetOption(u32, u32, mpsc::Sender<io::Result<i32>>),
    SetNonblocking(bool, mpsc::Sender<io::Result<()>>),
}

fn listener_request<T>(commands: &mpsc::Sender<ListenerCommand>,
                       command: impl FnOnce(mpsc::Sender<io::Result<T>>) -> ListenerCommand) -> io::Result<T> {
    let (sender, receiver) = mpsc::channel();
    commands.send(command(sender)).map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "listener task stopped"))?;
    receiver.recv().map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "listener task stopped"))?
}

fn listener_loop(native: SockAddrIn, commands: mpsc::Receiver<ListenerCommand>,
                 ready: mpsc::Sender<io::Result<SocketAddr>>) {
    // Parked between calls, as every socket is: this thread can be ended
    // while it waits, and the program's end then closes the socket.
    let setup = Socket::new(SOCK_STREAM).and_then(|socket| {
        let address = socket.with(|base, fd| {
            base.checked(unsafe { base.invoke::<-36>(fd as u32, 16, 0, 0, addr(&raw const native), 0, 0) })?;
            base.checked(unsafe { base.invoke::<-42>(fd as u32, 128, 0, 0, 0, 0, 0) })?;
            let mut address = SockAddrIn::default();
            let mut length = 16u32;
            base.checked(unsafe { base.invoke::<-102>(fd as u32, 0, 0, 0, addr(&raw mut address), addr(&raw mut length), 0) })?;
            address.into_addr()
        })?;
        Ok((socket, address))
    });
    let socket = match setup {
        Ok((socket, address)) => { let _ = ready.send(Ok(address)); socket }
        Err(error) => { let _ = ready.send(Err(error)); return; }
    };

    let mut pending = VecDeque::new();
    let mut nonblocking = false;
    loop {
        let command = if pending.is_empty() { commands.recv().ok() } else { commands.try_recv().ok() };
        if let Some(command) = command {
            match command {
                ListenerCommand::Accept(reply) => pending.push_back(reply),
                ListenerCommand::SetOption(level, name, value, reply) => { let _ = reply.send(socket.set_option(level, name, value)); }
                ListenerCommand::GetOption(level, name, reply) => { let _ = reply.send(socket.option(level, name)); }
                ListenerCommand::SetNonblocking(value, reply) => { nonblocking = value; let _ = reply.send(Ok(())); }
            }
        } else if pending.is_empty() { break; }

        if let Some(reply) = pending.front() {
            let accepted = Socket::unparked(SOCK_STREAM);
            let result = socket.with(|base, fd| {
                let mut address = SockAddrIn::default();
                let mut length = 16u32;
                let fd = base.checked(unsafe { base.invoke::<-48>(fd as u32, 0, 0, 0, addr(&raw mut address), addr(&raw mut length), 0) })?;
                accepted.adopt(base, fd)
                    .and_then(|socket| address.into_addr().map(|address| (TcpStream(socket), address)))
            });
            if !matches!(&result, Err(error) if error.kind() == ErrorKind::WouldBlock && !nonblocking) {
                let _ = reply.send(result);
                pending.pop_front();
            } else {
                crate::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

pub struct TcpListener {
    commands: mpsc::Sender<ListenerCommand>,
    address: SocketAddr,
}

impl TcpListener {
    pub fn bind<A: ToSocketAddrs>(address: A) -> io::Result<Self> {
        each_addr(address, |address| {
            let native = SockAddrIn::from_addr(address)?;
            let (commands, receiver) = mpsc::channel();
            let (ready, result) = mpsc::channel();
            crate::thread::Builder::new().name("novus-tcp-listener".into())
                .spawn(move || listener_loop(native, receiver, ready))?;
            let address = result.recv().map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "listener task stopped"))??;
            Ok(Self { commands, address })
        })
    }

    pub fn socket_addr(&self) -> io::Result<SocketAddr> { Ok(self.address) }

    pub fn accept(&self) -> io::Result<(TcpStream, SocketAddr)> {
        listener_request(&self.commands, ListenerCommand::Accept)
    }

    pub fn duplicate(&self) -> io::Result<Self> { Ok(Self { commands: self.commands.clone(), address: self.address }) }
    pub fn set_ttl(&self, value: u32) -> io::Result<()> {
        listener_request(&self.commands, |reply| ListenerCommand::SetOption(0, 4, value as i32, reply))
    }
    pub fn ttl(&self) -> io::Result<u32> {
        listener_request(&self.commands, |reply| ListenerCommand::GetOption(0, 4, reply)).map(|value| value as u32)
    }
    pub fn set_hop_limit_v6(&self, _: u8) -> io::Result<()> { unsupported_ipv6() }
    pub fn hop_limit_v6(&self) -> io::Result<u8> { unsupported_ipv6() }
    pub fn set_only_v6(&self, _: bool) -> io::Result<()> { unsupported_ipv6() }
    pub fn only_v6(&self) -> io::Result<bool> { unsupported_ipv6() }
    pub fn take_error(&self) -> io::Result<Option<io::Error>> {
        listener_request(&self.commands, |reply| ListenerCommand::GetOption(SOL_SOCKET, SO_ERROR, reply))
            .map(|code| (code != 0).then(|| socket_error(code)))
    }
    pub fn set_nonblocking(&self, value: bool) -> io::Result<()> {
        listener_request(&self.commands, |reply| ListenerCommand::SetNonblocking(value, reply))
    }
}

impl fmt::Debug for TcpListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_struct("TcpListener").finish_non_exhaustive() }
}

pub struct UdpSocket(Socket);

impl UdpSocket {
    pub fn bind<A: ToSocketAddrs>(address: A) -> io::Result<Self> {
        each_addr(address, |address| {
            let native = SockAddrIn::from_addr(address)?;
            let socket = Socket::new(SOCK_DGRAM)?;
            socket.with(|base, fd| {
                base.checked(unsafe { base.invoke::<-36>(fd as u32, 16, 0, 0, addr(&raw const native), 0, 0) })?;
                Ok(())
            })?;
            Ok(Self(socket))
        })
    }

    pub fn peer_addr(&self) -> io::Result<SocketAddr> { self.0.address(true) }
    pub fn socket_addr(&self) -> io::Result<SocketAddr> { self.0.address(false) }

    fn receive_from(&self, bytes: &mut [u8], flags: u32) -> io::Result<(usize, SocketAddr)> {
        let (nonblocking, timeout) = { let state = self.0.0.lock().unwrap(); (state.nonblocking, state.read_timeout) };
        let start = Instant::now();
        loop {
            let result = self.0.with(|base, fd| {
                let mut native = SockAddrIn::default();
                let mut length = 16u32;
                let received = base.checked(unsafe { base.invoke::<-72>(
                    fd as u32, bytes.len().min(i32::MAX as usize) as u32, flags, 0,
                    addr(bytes.as_mut_ptr()), addr(&raw mut native), addr(&raw mut length),
                ) })?;
                Ok((received as usize, native.into_addr()?))
            });
            match result {
                Err(ref error) if error.kind() == ErrorKind::WouldBlock && !nonblocking => wait_retry(start, timeout)?,
                other => return other,
            }
        }
    }

    pub fn recv_from(&self, bytes: &mut [u8]) -> io::Result<(usize, SocketAddr)> { self.receive_from(bytes, 0) }
    pub fn peek_from(&self, bytes: &mut [u8]) -> io::Result<(usize, SocketAddr)> { self.receive_from(bytes, MSG_PEEK) }

    pub fn send_to(&self, bytes: &[u8], address: &SocketAddr) -> io::Result<usize> {
        let native = SockAddrIn::from_addr(address)?;
        let (nonblocking, timeout) = { let state = self.0.0.lock().unwrap(); (state.nonblocking, state.write_timeout) };
        let start = Instant::now();
        loop {
            let result = self.0.with(|base, fd| {
                base.checked(unsafe { base.invoke::<-60>(
                    fd as u32, bytes.len().min(i32::MAX as usize) as u32, 0, 16,
                    addr(bytes.as_ptr()), addr(&raw const native), 0,
                ) }).map(|sent| sent as usize)
            });
            match result {
                Err(ref error) if error.kind() == ErrorKind::WouldBlock && !nonblocking => wait_retry(start, timeout)?,
                other => return other,
            }
        }
    }

    pub fn duplicate(&self) -> io::Result<Self> { Ok(Self(self.0.clone())) }
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> { self.0.set_timeout(timeout, SO_RCVTIMEO) }
    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> { self.0.set_timeout(timeout, SO_SNDTIMEO) }
    pub fn read_timeout(&self) -> io::Result<Option<Duration>> { self.0.timeout(SO_RCVTIMEO) }
    pub fn write_timeout(&self) -> io::Result<Option<Duration>> { self.0.timeout(SO_SNDTIMEO) }
    pub fn set_broadcast(&self, value: bool) -> io::Result<()> { self.0.set_option(SOL_SOCKET, 0x20, value.into()) }
    pub fn broadcast(&self) -> io::Result<bool> { self.0.option(SOL_SOCKET, 0x20).map(|value| value != 0) }
    pub fn set_multicast_loop_v4(&self, value: bool) -> io::Result<()> { self.0.set_byte_option(0, 11, u8::from(value)) }
    pub fn multicast_loop_v4(&self) -> io::Result<bool> { self.0.byte_option(0, 11).map(|value| value != 0) }
    pub fn set_multicast_ttl_v4(&self, value: u32) -> io::Result<()> {
        if value > u8::MAX as u32 { return Err(io::Error::new(ErrorKind::InvalidInput, "multicast TTL exceeds 255")); }
        self.0.set_byte_option(0, 10, value as u8)
    }
    pub fn multicast_ttl_v4(&self) -> io::Result<u32> { self.0.byte_option(0, 10).map(u32::from) }
    pub fn set_multicast_loop_v6(&self, _: bool) -> io::Result<()> { unsupported_ipv6() }
    pub fn multicast_loop_v6(&self) -> io::Result<bool> { unsupported_ipv6() }
    pub fn join_multicast_v4(&self, group: &Ipv4Addr, interface: &Ipv4Addr) -> io::Result<()> { self.0.membership(12, group, interface) }
    pub fn leave_multicast_v4(&self, group: &Ipv4Addr, interface: &Ipv4Addr) -> io::Result<()> { self.0.membership(13, group, interface) }
    pub fn join_multicast_v6(&self, _: &Ipv6Addr, _: u32) -> io::Result<()> { unsupported_ipv6() }
    pub fn leave_multicast_v6(&self, _: &Ipv6Addr, _: u32) -> io::Result<()> { unsupported_ipv6() }
    pub fn set_ttl(&self, value: u32) -> io::Result<()> { self.0.set_option(0, 4, value as i32) }
    pub fn ttl(&self) -> io::Result<u32> { self.0.option(0, 4).map(|value| value as u32) }
    pub fn set_hop_limit_v6(&self, _: u8) -> io::Result<()> { unsupported_ipv6() }
    pub fn hop_limit_v6(&self) -> io::Result<u8> { unsupported_ipv6() }
    pub fn set_multicast_hop_limit_v6(&self, _: u8) -> io::Result<()> { unsupported_ipv6() }
    pub fn multicast_hop_limit_v6(&self) -> io::Result<u8> { unsupported_ipv6() }
    pub fn take_error(&self) -> io::Result<Option<io::Error>> { self.0.take_error() }
    pub fn set_nonblocking(&self, value: bool) -> io::Result<()> { self.0.set_nonblocking(value) }
    pub fn recv(&self, bytes: &mut [u8]) -> io::Result<usize> { self.0.receive(bytes, 0) }
    pub fn peek(&self, bytes: &mut [u8]) -> io::Result<usize> { self.0.receive(bytes, MSG_PEEK) }
    pub fn send(&self, bytes: &[u8]) -> io::Result<usize> { self.0.send(bytes) }
    pub fn connect<A: ToSocketAddrs>(&self, address: A) -> io::Result<()> {
        each_addr(address, |address| {
            let native = SockAddrIn::from_addr(address)?;
            self.0.with(|base, fd| {
                base.checked(unsafe { base.invoke::<-54>(fd as u32, 16, 0, 0, addr(&raw const native), 0, 0) })?;
                Ok(())
            })
        })
    }
}

impl fmt::Debug for UdpSocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_struct("UdpSocket").finish_non_exhaustive() }
}

pub struct LookupHost {
    addresses: crate::vec::IntoIter<SocketAddr>,
}

impl Iterator for LookupHost {
    type Item = SocketAddr;
    fn next(&mut self) -> Option<Self::Item> { self.addresses.next() }
}

pub fn lookup_host(host: &str, port: u16) -> io::Result<LookupHost> {
    let base = Base::open()?;
    let addresses = if let Ok(ip) = host.parse::<Ipv4Addr>() {
        vec![SocketAddr::V4(SocketAddrV4::new(ip, port))]
    } else {
        let hostname = CString::new(host).map_err(|_| io::Error::new(ErrorKind::InvalidInput, "NUL in hostname"))?;
        let entry = crate::ptr::with_exposed_provenance::<HostEnt>(
            unsafe { base.invoke::<-210>(0, 0, 0, 0, addr(hostname.as_ptr()), 0, 0) } as u32 as usize,
        );
        if entry.is_null() {
            let code = unsafe { base.call::<-162>(0, 0, 0, 0, 0, 0, 0, 0) } as i32;
            return Err(if code == 0 {
                io::Error::new(ErrorKind::NotFound, format!("hostname lookup failed: {host}"))
            } else {
                socket_error(code)
            });
        }
        let entry = unsafe { &*entry };
        if entry.address_type != AF_INET as i32 || entry.address_length != 4 || entry.addresses.is_null() {
            return unsupported_ipv6();
        }
        let mut addresses = Vec::new();
        let mut index = 0usize;
        loop {
            let pointer = unsafe { *entry.addresses.add(index) };
            if pointer.is_null() { break; }
            let octets = unsafe { crate::ptr::read_unaligned(pointer.cast::<[u8; 4]>()) };
            addresses.push(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::from(octets), port)));
            index += 1;
        }
        addresses
    };
    Ok(LookupHost { addresses: addresses.into_iter() })
}
