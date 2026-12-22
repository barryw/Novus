use crate::{Dos, Library};
use amiga_sys::exit::{Reserved, Tracked};
use amiga_sys::{dos, exec, exec_base, types as t};
use core::{arch::asm, ffi::{CStr, c_char}, marker::PhantomData, net::Ipv4Addr, ptr::{null, null_mut}};

const AF_INET: u32 = 2;
const SOCK_STREAM: u32 = 1;
const SOCK_DGRAM: u32 = 2;
const FD_SETSIZE: i32 = 256;
const FIONBIO: u32 = 0x8004_667e;
// NDK 3.2R4 bsdsocket: _IOWR('i', 36, ifconf) and _IOWR('i', 17, ifreq).
const SIOCGIFCONF: u32 = 0xc008_6924;
const SIOCGIFFLAGS: u32 = 0xc020_6911;
const IFF_UP: u16 = 1;
const IFF_RUNNING: u16 = 0x40;
const SOL_SOCKET: u32 = 0xffff;
const SO_ERROR: u32 = 0x1007;
const EINTR: i32 = 4;
const EAGAIN: i32 = 35;
const EINPROGRESS: i32 = 36;
const EADDRINUSE: i32 = 48;

#[repr(C)]
struct SockAddrIn { len: u8, family: u8, port: u16, address: u32, zero: [u8; 8] }
impl SockAddrIn {
    fn new(port: u16, address: [u8; 4]) -> Self {
        Self { len: 16, family: AF_INET as u8, port: port.to_be(),
            address: u32::from_be_bytes(address), zero: [0; 8] }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct IfReq { name: [u8; 16], data: [u8; 16] }

#[repr(C)]
struct IfConf { len: i32, entries: *mut IfReq }

const _: () = assert!(core::mem::size_of::<IfReq>() == 32);
const _: () = assert!(core::mem::size_of::<IfConf>() == 8);

#[repr(C)]
struct HostEnt {
    name: *const c_char,
    aliases: *const *const c_char,
    address_type: i32,
    address_length: i32,
    addresses: *const *const u8,
}

#[repr(C)]
struct DomainNameServerNode {
    node: t::MinNode,
    size: i32,
    address: *const c_char,
    use_count: i32,
}

const _: () = assert!(core::mem::size_of::<DomainNameServerNode>() == 20);

#[repr(C)]
struct TimeVal { seconds: i32, microseconds: i32 }

type FdSet = [u32; 8];
fn fd_set(fd: i32) -> FdSet {
    let mut bits = [0; 8];
    bits[fd as usize / 32] = 1u32 << (fd as usize % 32);
    bits
}

/// Failure to open, resolve, connect, or transfer through `bsdsocket.library`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketError {
    /// No compatible `bsdsocket.library` is installed or networking is down.
    Unavailable,
    /// Hostname is not UTF-8 or cannot be resolved to IPv4.
    Resolve,
    /// Socket allocation failed.
    Open,
    /// Socket descriptor exceeds the selectable range.
    TooManySockets,
    /// No reserved source port could be bound.
    Bind,
    /// Nonblocking mode could not be enabled.
    Configure,
    /// Connect failed or server refused connection.
    Connect,
    /// Deadline expired before operation finished.
    Timeout,
    /// Ctrl-C cancelled the operation.
    Interrupted,
    /// Send, receive, or socket readiness failed.
    Transfer,
}

/// IPv4 link state reported by `bsdsocket.library`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipv4Status {
    /// Nonloopback IPv4 interface reports both UP and RUNNING.
    Online,
    /// Interface query worked, but no active nonloopback IPv4 link was found.
    NoActiveLink,
    /// Interface query failed; `gethostid()` reports nonloopback IPv4.
    Configured,
    /// Interface query failed and `gethostid()` reports no usable IPv4 address.
    NoAddress,
}

/// Open `bsdsocket.library` for one AmigaDOS worker process.
///
/// Closed when dropped, or when the program ends if it is forgotten (see
/// [`amiga_sys::exit`]); a [`TcpStream`] made from it that is forgotten is
/// closed first. Errors are read with `Errno()`, so the library is given no
/// program memory to write an error code into.
pub struct SocketLibrary<'d> {
    library: Library,
    dos: &'d Dos,
    _local: PhantomData<*mut ()>,
}

impl<'d> SocketLibrary<'d> {
    /// Open `bsdsocket.library` version 3 or newer.
    pub fn open(dos: &'d Dos) -> Result<Self, SocketError> {
        Self::open_version(dos, 3)
    }

    /// Open the socket provider with a caller-specified minimum version.
    /// This SDK requires at least version 3.
    pub fn open_version(dos: &'d Dos, minimum: u32) -> Result<Self, SocketError> {
        let library = Library::open(c"bsdsocket.library", minimum.max(3))
            .ok_or(SocketError::Unavailable)?;
        Ok(Self { library, dos, _local: PhantomData })
    }

    fn base(&self) -> u32 { self.library.raw() as u32 }

    /// Parse an IPv4 literal using this provider's native `inet_addr` rules.
    ///
    /// Legacy numeric spellings are provider-specific. Invalid input and the
    /// broadcast address both return `None`, as specified by the BSD interface.
    pub fn parse_ipv4_literal(&self, text: &str) -> Option<Ipv4Addr> {
        let text = alloc::ffi::CString::new(text).ok()?;
        let base = self.library.raw();
        // SAFETY: this guard owns the socket base. Check that its vector exists;
        // inet_addr only reads the NUL-terminated string during this call.
        let address = unsafe {
            if (*base).lib_NegSize < 180 { return None; }
            amiga_sys::bsdsocket::inet_addr(base, text.as_ptr().cast_mut().cast())
        };
        (address != u32::MAX).then(|| Ipv4Addr::from(address))
    }

    /// First IPv4 DNS server in the live `bsdsocket.library` resolver list.
    /// Older AmiTCP stacks have no DNS-list vectors; pass an explicit server there.
    pub fn default_dns_server(&self) -> Option<Ipv4Addr> {
        let header = self.library.raw().cast::<t::Library>();
        // SAFETY: this library remains open for self's lifetime. Check both
        // version and negative vector span before calling optional DNS vectors.
        if unsafe { (*header).lib_Version < 4 || (*header).lib_NegSize < 534 } {
            return None;
        }
        // The NDK defines this capability tag for optional DNS vectors.
        let mut supported = 0u32;
        let tags = [t::TagItem { ti_Tag: 0x8000_806c, ti_Data: &raw mut supported as u32 },
            t::TagItem { ti_Tag: 0, ti_Data: 0 }];
        if unsafe { raw_socket_base_tags(self.base(), tags.as_ptr()) } != 0 || supported == 0 {
            return None;
        }
        let list = unsafe { raw_obtain_dns_list(self.base()) };
        if list.is_null() { return None; }
        let mut node = unsafe { (*list).lh_Head.cast::<t::MinNode>() };
        let mut server = None;
        while !node.is_null() && unsafe { !(*node).mln_Succ.is_null() } {
            // SAFETY: bsdsocket.library returns DomainNameServerNode entries in this
            // copied list. Address stays live until the list is released.
            let entry = unsafe { &*node.cast::<DomainNameServerNode>() };
            if entry.size >= 20 && !entry.address.is_null() {
                server = unsafe { CStr::from_ptr(entry.address) }.to_str().ok()
                    .and_then(|text| text.parse().ok());
                if server.is_some() { break; }
            }
            node = entry.node.mln_Succ;
        }
        // SAFETY: this list came from ObtainDomainNameServerList above.
        unsafe { raw_release_dns_list(self.base(), list) };
        server
    }

    /// Check Amiga IPv4 interfaces without contacting a remote host.
    ///
    /// `Configured` means the stack has an address but could not report link
    /// flags. Treat it as usable only with that limitation. This opens one
    /// temporary datagram socket and closes it before returning.
    pub fn ipv4_status(&self) -> Ipv4Status {
        let base = self.base();
        let fd = unsafe { raw_socket(base, SOCK_DGRAM) };
        if fd >= 0 {
            let mut entries = [IfReq { name: [0; 16], data: [0; 16] }; 8];
            let mut config = IfConf { len: core::mem::size_of_val(&entries) as i32,
                entries: entries.as_mut_ptr() };
            let queried = unsafe { raw_ioctl(base, fd, SIOCGIFCONF, &mut config) } == 0
                && config.len >= 0 && config.len as usize <= core::mem::size_of_val(&entries);
            let mut online = false;
            if queried {
                for entry in &entries[..config.len as usize / core::mem::size_of::<IfReq>()] {
                    let address = &entry.data[4..8];
                    if entry.data[1] != AF_INET as u8 || address.iter().all(|&byte| byte == 0)
                        || address[0] == 127 { continue; }
                    let mut flags = IfReq { name: [0; 16], data: [0; 16] };
                    flags.name[..15].copy_from_slice(&entry.name[..15]);
                    if unsafe { raw_ioctl(base, fd, SIOCGIFFLAGS, &mut flags) } == 0
                        && u16::from_be_bytes([flags.data[0], flags.data[1]]) & (IFF_UP | IFF_RUNNING)
                            == (IFF_UP | IFF_RUNNING) {
                        online = true;
                        break;
                    }
                }
            }
            unsafe { raw_close(base, fd); }
            if queried { return if online { Ipv4Status::Online } else { Ipv4Status::NoActiveLink }; }
        }
        let address = unsafe { raw_gethostid(base) };
        if address != 0 && address >> 24 != 127 { Ipv4Status::Configured } else { Ipv4Status::NoAddress }
    }

    /// Return current AmigaDOS clock in 50 Hz ticks, useful for RPC IDs.
    pub fn ticks(&self) -> u32 {
        let mut stamp = t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 };
        // SAFETY: `stamp` is writable and `dos` remains open for this guard.
        unsafe { dos::DateStamp(self.dos.raw(), &mut stamp); }
        (stamp.ds_Days as u32).wrapping_mul(86_400 * 50)
            .wrapping_add((stamp.ds_Minute as u32).wrapping_mul(60 * 50))
            .wrapping_add(stamp.ds_Tick as u32)
    }

    fn wait(&self, fd: i32, deadline: u32, writing: bool) -> Result<(), SocketError> {
        loop {
            if cancelled() { return Err(SocketError::Interrupted); }
            let remaining = deadline.wrapping_sub(self.ticks()) as i32;
            if remaining <= 0 { return Err(SocketError::Timeout); }
            let mut fds = fd_set(fd);
            let mut timeout = TimeVal { seconds: remaining / 50, microseconds: (remaining % 50) * 20_000 };
            let mut signals = t::SIGBREAKF_CTRL_C;
            let (read, write) = if writing { (null_mut(), &mut fds as *mut _) }
                else { (&mut fds as *mut _, null_mut()) };
            let ready = unsafe { raw_waitselect(self.base(), fd + 1, read, write, &mut timeout, &mut signals) };
            if signals & t::SIGBREAKF_CTRL_C != 0 { return Err(SocketError::Interrupted); }
            if cancelled() { return Err(SocketError::Interrupted); }
            if ready > 0 { return Ok(()); }
            if ready == 0 { return Err(SocketError::Timeout); }
            if unsafe { raw_errno(self.base()) } != EINTR { return Err(SocketError::Transfer); }
        }
    }

    fn resolve(&self, host: &CStr) -> Result<[u8; 4], SocketError> {
        let text = host.to_str().map_err(|_| SocketError::Resolve)?;
        if let Ok(ip) = text.parse::<Ipv4Addr>() { return Ok(ip.octets()); }
        let ptr = unsafe { raw_gethostbyname(self.base(), host.as_ptr()) };
        if ptr.is_null() { return Err(SocketError::Resolve); }
        // SAFETY: bsdsocket.library owns the hostent until its next resolver call. Copy address now.
        let entry = unsafe { &*ptr };
        if entry.address_type != AF_INET as i32 || entry.address_length != 4 || entry.addresses.is_null() {
            return Err(SocketError::Resolve);
        }
        let first = unsafe { *entry.addresses };
        if first.is_null() { return Err(SocketError::Resolve); }
        Ok(unsafe { core::ptr::read_unaligned(first.cast::<[u8; 4]>()) })
    }

    /// Open TCP connection to `host:port` with one deadline for connect and I/O.
    ///
    /// `reserved` tries source ports 1023 down to 512. `timeout_ticks` must be
    /// positive and less than 2³¹; 400 ticks gives C Configgy's 8 seconds.
    pub fn connect(&self, host: &CStr, port: u16, reserved: bool,
        timeout_ticks: u32) -> Result<TcpStream<'_>, SocketError> {
        if port == 0 || timeout_ticks == 0 || timeout_ticks >= 0x8000_0000 {
            return Err(SocketError::Connect);
        }
        let address = Ipv4Addr::from(self.resolve(host)?);
        self.connect_ipv4(address, port, reserved, timeout_ticks)
    }

    /// Connect directly to a parsed IPv4 address, without a resolver lookup.
    pub fn connect_ipv4(&self, address: Ipv4Addr, port: u16, reserved: bool,
        timeout_ticks: u32) -> Result<TcpStream<'_>, SocketError> {
        if port == 0 || timeout_ticks == 0 || timeout_ticks >= 0x8000_0000 {
            return Err(SocketError::Connect);
        }
        let address = address.octets();
        let deadline = self.ticks().wrapping_add(timeout_ticks);
        let node = Reserved::<HeldSocket>::new().ok_or(SocketError::Open)?;
        let fd = unsafe { raw_socket(self.base(), SOCK_STREAM) };
        if fd < 0 { return Err(SocketError::Open); }
        // SAFETY: FindTask(NULL) only reads. The stream borrows this library,
        // so it cannot outlive the parent named.
        let held = unsafe {
            let task = exec::FindTask(exec_base(), null());
            node.list(HeldSocket { base: self.base(), fd, task }, self.library.parent())
        };
        let stream = TcpStream { socket: self, fd, deadline, _held: held };
        if fd >= FD_SETSIZE { return Err(SocketError::TooManySockets); }
        if reserved {
            let mut bound = false;
            for source_port in (512..=1023).rev() {
                let local = SockAddrIn::new(source_port, [0; 4]);
                if unsafe { raw_bind(self.base(), fd, &local) } == 0 { bound = true; break; }
                if unsafe { raw_errno(self.base()) } != EADDRINUSE { break; }
            }
            if !bound { return Err(SocketError::Bind); }
        }
        let mut nonblocking = 1u32;
        if unsafe { raw_ioctl(self.base(), fd, FIONBIO, &mut nonblocking) } < 0 {
            return Err(SocketError::Configure);
        }
        let peer = SockAddrIn::new(port, address);
        if unsafe { raw_connect(self.base(), fd, &peer) } < 0 {
            let error = unsafe { raw_errno(self.base()) };
            if error != EINPROGRESS && error != EAGAIN { return Err(SocketError::Connect); }
            stream.wait(true)?;
            let mut result = 0i32;
            let mut length = 4u32;
            if unsafe { raw_getsockopt(self.base(), fd, SOL_SOCKET, SO_ERROR, &mut result, &mut length) } < 0
                || length != 4 || result != 0 { return Err(SocketError::Connect); }
        }
        Ok(stream)
    }

    /// Connect a datagram socket to one IPv4 peer, with one deadline for I/O.
    /// A connected socket receives packets only from that peer. The socket is
    /// closed when dropped, on program exit, or on any setup failure.
    pub fn udp_connect(&self, address: Ipv4Addr, port: u16,
        timeout_ticks: u32) -> Result<UdpSocket<'_>, SocketError> {
        if port == 0 || timeout_ticks == 0 || timeout_ticks >= 0x8000_0000 {
            return Err(SocketError::Connect);
        }
        let deadline = self.ticks().wrapping_add(timeout_ticks);
        let node = Reserved::<HeldSocket>::new().ok_or(SocketError::Open)?;
        let fd = unsafe { raw_socket(self.base(), SOCK_DGRAM) };
        if fd < 0 { return Err(SocketError::Open); }
        // SAFETY: FindTask(NULL) only reads. The socket borrows this library,
        // and the held node closes its descriptor before its parent library.
        let held = unsafe {
            let task = exec::FindTask(exec_base(), null());
            node.list(HeldSocket { base: self.base(), fd, task }, self.library.parent())
        };
        let datagram = UdpSocket { socket: self, fd, deadline, _held: held };
        if fd >= FD_SETSIZE { return Err(SocketError::TooManySockets); }
        let mut nonblocking = 1u32;
        if unsafe { raw_ioctl(self.base(), fd, FIONBIO, &mut nonblocking) } < 0 {
            return Err(SocketError::Configure);
        }
        let peer = SockAddrIn::new(port, address.octets());
        if unsafe { raw_connect(self.base(), fd, &peer) } < 0 {
            let error = unsafe { raw_errno(self.base()) };
            if error != EINPROGRESS && error != EAGAIN { return Err(SocketError::Connect); }
            datagram.wait(true)?;
            let mut result = 0i32;
            let mut length = 4u32;
            if unsafe { raw_getsockopt(self.base(), fd, SOL_SOCKET, SO_ERROR, &mut result, &mut length) } < 0
                || length != 4 || result != 0 { return Err(SocketError::Connect); }
        }
        Ok(datagram)
    }
}

/// Connected TCP socket, closed when dropped, including after failed
/// exchanges, or when its library is closed or the program ends if it is
/// forgotten (see [`amiga_sys::exit`]).
pub struct TcpStream<'a> { socket: &'a SocketLibrary<'a>, fd: i32, deadline: u32, _held: Tracked<HeldSocket> }

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for TcpStream<'_> {
    fn drop(&mut self) {}
}

/// One socket, closed once by the process that made it. A library base
/// serves only the process that opened it, so on another (the program's end,
/// for a stream a worker forgot) the socket is left to closing the library,
/// which frees every socket made from it (Autodocs: CloseSocket).
struct HeldSocket {
    base: u32,
    fd: i32,
    task: *mut t::Task,
}

impl Drop for HeldSocket {
    fn drop(&mut self) {
        // SAFETY: FindTask(NULL) only reads. The socket was made from this
        // base, which is still open: it is the parent, closed after this.
        unsafe {
            if exec::FindTask(exec_base(), null()) == self.task {
                raw_close(self.base, self.fd);
            }
        }
    }
}

impl TcpStream<'_> {
    fn wait(&self, writing: bool) -> Result<(), SocketError> {
        self.socket.wait(self.fd, self.deadline, writing)
    }

    /// Start a fresh deadline for the next transfer. Use this for protocols
    /// with an idle timeout rather than one deadline for the whole stream.
    pub fn renew_deadline(&mut self, timeout_ticks: u32) -> Result<(), SocketError> {
        if timeout_ticks == 0 || timeout_ticks >= 0x8000_0000 {
            return Err(SocketError::Configure);
        }
        self.deadline = self.socket.ticks().wrapping_add(timeout_ticks);
        Ok(())
    }

    /// Send all bytes before connection deadline.
    pub fn write_all(&self, mut bytes: &[u8]) -> Result<(), SocketError> {
        while !bytes.is_empty() {
            self.wait(true)?;
            let amount = unsafe { raw_send(self.socket.base(), self.fd, bytes) };
            if amount < 0 && matches!(unsafe { raw_errno(self.socket.base()) }, EINTR | EAGAIN) { continue; }
            if amount <= 0 || amount as usize > bytes.len() { return Err(SocketError::Transfer); }
            bytes = &bytes[amount as usize..];
        }
        Ok(())
    }

    /// Closes the sending half so a peer can finish reading before it replies.
    pub fn shutdown_write(&self) -> Result<(), SocketError> {
        // SAFETY: this stream owns a live TCP descriptor; SHUT_WR is 1.
        (unsafe { raw_shutdown(self.socket.base(), self.fd, 1) } == 0)
            .then_some(()).ok_or(SocketError::Transfer)
    }

    /// Receive at most `bytes.len()` bytes before the current deadline.
    /// Zero means EOF for a nonempty buffer.
    pub fn read_some(&self, bytes: &mut [u8]) -> Result<usize, SocketError> {
        if bytes.is_empty() {
            return Ok(0);
        }
        loop {
            if cancelled() {
                return Err(SocketError::Interrupted);
            }
            if self.deadline.wrapping_sub(self.socket.ticks()) as i32 <= 0 {
                return Err(SocketError::Timeout);
            }
            // Some stacks can miss a readiness wakeup for data already queued.
            let amount = unsafe { raw_recv(self.socket.base(), self.fd, bytes) };
            if amount >= 0 {
                return (amount as usize <= bytes.len())
                    .then_some(amount as usize)
                    .ok_or(SocketError::Transfer);
            }
            match unsafe { raw_errno(self.socket.base()) } {
                EINTR => continue,
                EAGAIN => self.wait(false)?,
                _ => return Err(SocketError::Transfer),
            }
        }
    }

    /// Receive exactly `bytes.len()` bytes before the current deadline.
    pub fn read_exact(&self, mut bytes: &mut [u8]) -> Result<(), SocketError> {
        while !bytes.is_empty() {
            let amount = self.read_some(bytes)?;
            if amount == 0 {
                return Err(SocketError::Transfer);
            }
            bytes = &mut bytes[amount..];
        }
        Ok(())
    }
}

/// Connected IPv4 datagram socket with a deadline and tracked cleanup.
pub struct UdpSocket<'a> { socket: &'a SocketLibrary<'a>, fd: i32, deadline: u32, _held: Tracked<HeldSocket> }

impl Drop for UdpSocket<'_> {
    fn drop(&mut self) {}
}

impl UdpSocket<'_> {
    fn wait(&self, writing: bool) -> Result<(), SocketError> {
        self.socket.wait(self.fd, self.deadline, writing)
    }

    /// Start a fresh deadline for the next datagram operation. Useful for a
    /// socket that sends or receives periodically over a long lifetime.
    pub fn renew_deadline(&mut self, timeout_ticks: u32) -> Result<(), SocketError> {
        if timeout_ticks == 0 || timeout_ticks >= 0x8000_0000 {
            return Err(SocketError::Configure);
        }
        self.deadline = self.socket.ticks().wrapping_add(timeout_ticks);
        Ok(())
    }

    /// Send one complete datagram to the connected peer before the deadline.
    pub fn send(&self, bytes: &[u8]) -> Result<(), SocketError> {
        loop {
            self.wait(true)?;
            let amount = unsafe { raw_send(self.socket.base(), self.fd, bytes) };
            if amount < 0 && matches!(unsafe { raw_errno(self.socket.base()) }, EINTR | EAGAIN) { continue; }
            return if amount as usize == bytes.len() { Ok(()) } else { Err(SocketError::Transfer) };
        }
    }

    /// Receive one datagram from the connected peer before the deadline.
    pub fn receive(&self, bytes: &mut [u8]) -> Result<usize, SocketError> {
        loop {
            self.wait(false)?;
            let amount = unsafe { raw_recv(self.socket.base(), self.fd, bytes) };
            if amount < 0 && matches!(unsafe { raw_errno(self.socket.base()) }, EINTR | EAGAIN) { continue; }
            return if amount < 0 || amount as usize > bytes.len() {
                Err(SocketError::Transfer)
            } else {
                Ok(amount as usize)
            };
        }
    }
}

fn cancelled() -> bool {
    // SAFETY: SetSignal reads and clears this task's own Ctrl-C bit.
    unsafe { exec::SetSignal(exec_base(), 0, t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 }
}

// NDK 3.2R4 SFD `bsdsocket_lib.sfd` defines offsets and registers.
// Each call preserves A6, as generated NDK wrappers do.
unsafe fn raw_socket(base: u32, kind: u32) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-30, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") AF_INET => result,
        inlateout("d1") kind => _, inlateout("d2") 0u32 => _,
        lateout("a0") _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_bind(base: u32, fd: i32, address: &SockAddrIn) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-36, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("a0") address as *const _ as u32 => _, inlateout("d1") 16u32 => _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_connect(base: u32, fd: i32, address: &SockAddrIn) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-54, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("a0") address as *const _ as u32 => _, inlateout("d1") 16u32 => _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_send(base: u32, fd: i32, bytes: &[u8]) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-66, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("a0") bytes.as_ptr() as u32 => _, inlateout("d1") bytes.len() as u32 => _,
        inlateout("d2") 0u32 => _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_recv(base: u32, fd: i32, bytes: &mut [u8]) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-78, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("a0") bytes.as_mut_ptr() as u32 => _, inlateout("d1") bytes.len() as u32 => _,
        inlateout("d2") 0u32 => _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_shutdown(base: u32, fd: i32, how: u32) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-84, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("d1") how => _, lateout("a0") _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_getsockopt(base: u32, fd: i32, level: u32, option: u32,
    value: &mut i32, length: &mut u32) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-96, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("d1") level => _, inlateout("d2") option => _,
        inlateout("a0") value as *mut _ as u32 => _, inlateout("a1") length as *mut _ as u32 => _); }
    result as i32
}

unsafe fn raw_ioctl<T>(base: u32, fd: i32, request: u32, argument: &mut T) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-114, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => result,
        inlateout("d1") request => _, inlateout("a0") argument as *mut _ as u32 => _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_gethostid(base: u32) -> u32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-288, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, lateout("d0") result, lateout("d1") _, lateout("a0") _, lateout("a1") _); }
    result
}

unsafe fn raw_close(base: u32, fd: i32) {
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-120, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") fd as u32 => _, lateout("d1") _, lateout("a0") _, lateout("a1") _); }
}

unsafe fn raw_waitselect(base: u32, nfds: i32, read: *mut FdSet, write: *mut FdSet,
    timeout: &mut TimeVal, signals: &mut u32) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-126, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("d0") nfds as u32 => result,
        inlateout("a0") read as u32 => _, inlateout("a1") write as u32 => _,
        inlateout("a2") null::<u8>() as u32 => _, inlateout("a3") timeout as *mut _ as u32 => _,
        inlateout("d1") signals as *mut _ as u32 => _); }
    result as i32
}

unsafe fn raw_errno(base: u32) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-162, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, lateout("d0") result, lateout("d1") _, lateout("a0") _, lateout("a1") _); }
    result as i32
}

unsafe fn raw_gethostbyname(base: u32, host: *const c_char) -> *const HostEnt {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-210, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, lateout("d0") result, inlateout("a0") host as u32 => _,
        lateout("d1") _, lateout("a1") _); }
    result as *const HostEnt
}

unsafe fn raw_obtain_dns_list(base: u32) -> *mut t::List {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-534, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, lateout("d0") result, lateout("d1") _, lateout("a0") _, lateout("a1") _); }
    result as *mut t::List
}

unsafe fn raw_release_dns_list(base: u32, list: *mut t::List) {
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-528, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("a0") list as u32 => _, lateout("d0") _, lateout("d1") _, lateout("a1") _); }
}

unsafe fn raw_socket_base_tags(base: u32, tags: *const t::TagItem) -> i32 {
    let result: u32;
    unsafe { asm!("move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-294, %a6)", "move.l (%sp)+, %a6",
        base = in(reg) base, inlateout("a0") tags as u32 => _, lateout("d0") result,
        lateout("d1") _, lateout("a1") _); }
    result as i32
}
