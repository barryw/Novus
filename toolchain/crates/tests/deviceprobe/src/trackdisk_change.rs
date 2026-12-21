//! Native Exec caller for trackdisk change registrations and live media transitions.
use super::{
    Io, close, copy, delete, do_io, done, exec, exec_base, flush, loaded, open, send, t, wait,
};
use core::{ffi::CStr, mem::size_of, ptr::null_mut};
use std::{
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    time::{Duration, Instant},
};

static MODERN: AtomicU32 = AtomicU32::new(0);
static LEGACY: AtomicU32 = AtomicU32::new(0);
unsafe extern "m68k-amiga-server" fn interrupt(data: *mut AtomicU32) -> u32 {
    unsafe { (*data).fetch_add(1, Relaxed) };
    0
}

fn descriptor(counter: &'static AtomicU32) -> t::Interrupt {
    let mut irq: t::Interrupt = unsafe { core::mem::zeroed() };
    irq.is_Node.ln_Type = t::NT_INTERRUPT as u8;
    irq.is_Data = (counter as *const AtomicU32).cast_mut().cast();
    // NDK declares a generic function pointer. Exec passes is_Data in A1.
    irq.is_Code = Some(unsafe { core::mem::transmute(interrupt as *const ()) });
    irq
}

struct Device(Io);
impl Drop for Device {
    fn drop(&mut self) {
        close(self.0);
    }
}
fn device(name: &CStr, unit: u32, port: *mut t::MsgPort) -> Result<Device, String> {
    open(name, unit, port)
        .map(Device)
        .map_err(|err| format!("open {name:?} unit {unit}: {err}"))
}

fn scalar(d: &Device, command: u32, length: u32) -> (i8, u32) {
    do_io(d.0, command as u16, null_mut(), length, 0)
}

fn expect<T: std::fmt::Debug + PartialEq>(got: T, want: T, label: &str) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{label}: {got:?}, expected {want:?}"))
    }
}

// Own the request and keep the descriptor live until the corresponding reply.
struct Registration<'a> {
    io: Io,
    _irq: &'a mut t::Interrupt,
    active: bool,
}
impl<'a> Registration<'a> {
    fn add(d: &Device, port: *mut t::MsgPort, irq: &'a mut t::Interrupt) -> Result<Self, String> {
        let io = copy(d.0, port);
        send(
            io,
            t::TD_ADDCHANGEINT as u16,
            (irq as *mut t::Interrupt).cast(),
            size_of::<t::Interrupt>() as u32,
            0,
        );
        if done(io) {
            let rc = wait(io);
            delete(io);
            return Err(format!("ADD unexpectedly completed: {rc:?}"));
        }
        Ok(Self {
            io,
            _irq: irq,
            active: true,
        })
    }

    fn remove(&mut self) -> Result<(), String> {
        unsafe {
            (*self.io).io_Command = t::TD_REMCHANGEINT as u16;
            (*self.io).io_Flags = 0;
            exec::SendIO(exec_base(), self.io.cast());
        }
        self.active = false;
        expect(wait(self.io), (0, 0), "REM")
    }

    fn aborted(&mut self) -> Result<(), String> {
        if !done(self.io) {
            return Err("pending registration was not released".into());
        }
        self.active = false;
        expect(
            wait(self.io).0,
            t::IOERR_ABORTED as i8,
            "aborted change request",
        )
    }
}
impl Drop for Registration<'_> {
    fn drop(&mut self) {
        if self.active {
            if !done(self.io) {
                unsafe {
                    exec::AbortIO(exec_base(), self.io.cast());
                }
            }
            wait(self.io);
        }
        delete(self.io);
    }
}

struct Legacy<'a> {
    device: &'a Device,
    _irq: &'a mut t::Interrupt,
}
impl<'a> Legacy<'a> {
    fn install(device: &'a Device, irq: &'a mut t::Interrupt) -> Result<Self, String> {
        expect(
            do_io(
                device.0,
                t::TD_REMOVE as u16,
                (irq as *mut t::Interrupt).cast(),
                0,
                0,
            ),
            (0, 0),
            "TD_REMOVE",
        )?;
        Ok(Self { device, _irq: irq })
    }
}
impl Drop for Legacy<'_> {
    fn drop(&mut self) {
        scalar(self.device, t::TD_REMOVE, 0);
    }
}

fn interrupts(modern: u32, legacy: u32, seconds: u64) -> Result<(), String> {
    let goal = (modern, legacy);
    let start = Instant::now();
    loop {
        let counts = (MODERN.load(Relaxed), LEGACY.load(Relaxed));
        if counts == goal {
            return Ok(());
        }
        if counts.0 > modern || counts.1 > legacy || start.elapsed() >= Duration::from_secs(seconds)
        {
            return expect(counts, goal, "interrupt counts");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn fixture(port: *mut t::MsgPort) -> Result<(), String> {
    let file = c"RAM:OU21/trackdisk-change-smoke.device";
    let name = c"trackdisk-change-smoke.device";
    let mut checkpoints = Vec::with_capacity(2);
    for round in 0..4 {
        match open(file, 1, port) {
            Ok(io) => { close(io); return Err("unavailable drive opened".into()); }
            Err(code) => expect(code, t::IOERR_OPENFAIL as i8, "worker failed first sample")?,
        }
        let d = device(file, 0, port)?;
        let mut first = descriptor(&MODERN);
        let mut second = descriptor(&LEGACY);
        MODERN.store(0, Relaxed);
        LEGACY.store(0, Relaxed);
        let mut reg = Registration::add(&d, port, &mut first)?;
        reg.remove()?; // same request, no intervening task switch required
        drop(reg);
        let mut reg = Registration::add(&d, port, &mut first)?;
        let other = device(name, 0, port)?;
        let old = Legacy::install(&other, &mut second)?;
        expect(scalar(&d, 30, 0), (0, 0), "arm poll")?;
        interrupts(1, 1, 4)?; // no request or manual wake to drive the poll
        expect(scalar(&d, t::TD_CHANGENUM, 0), (0, 1), "cached generation")?;
        reg.remove()?;
        expect(scalar(&d, 31, 0), (0, 0), "quick change")?;
        interrupts(1, 2, 2)?;
        drop(old);
        drop(other);
        drop(reg);
        for command in [0, t::CMD_FLUSH, t::CMD_RESET] {
            let mut r = Registration::add(&d, port, &mut first)?;
            if command == 0 {
                unsafe {
                    exec::AbortIO(exec_base(), r.io.cast());
                }
            } else {
                expect(scalar(&d, command, 0), (0, 0), "flush/reset")?;
            }
            r.aborted()?;
        }
        let mut r = Registration::add(&d, port, &mut first)?;
        drop(d);
        r.aborted()?;
        drop(r);
        let free = flush();
        if loaded(name) {
            return Err("change fixture still resident".into());
        }
        if round == 1 || round == 3 {
            checkpoints.push(free);
        }
    }
    expect(checkpoints[1], checkpoints[0], "memory after expunge")?;
    println!(
        "PASS trackdisk polling, quick update, simultaneous legacy and modern subscribers, removal, abort, flush, reset, refused unit, final close and expunge"
    );
    Ok(())
}

fn disc(d: &Device, name: &[u8]) -> Result<(), String> {
    let mut pvd = [0; 2048];
    expect(
        do_io(d.0, t::CMD_READ as u16, pvd.as_mut_ptr(), 2048, 16 * 2048),
        (0, 2048),
        "read disc label",
    )?;
    let label = &pvd[40..72];
    if &pvd[..7] != b"\x01CD001\x01"
        || !label.starts_with(name)
        || !label[name.len()..].iter().all(|b| matches!(b, 0 | b' '))
    {
        return Err(format!("unexpected CD label {label:?}"));
    }
    Ok(())
}

pub(super) fn cd(port: *mut t::MsgPort) -> Result<(), String> {
    let d = device(c"RAM:OU21/miggy1200cd-rust.device", 0, port)?;
    let native = device(c"miggy1200cd.device", 0, port)?;
    disc(&d, b"WATCHCHECK")?;
    let (rc, initial) = scalar(&d, t::TD_CHANGENUM, 0);
    expect(rc, 0, "initial generation")?;
    let mut first = descriptor(&MODERN);
    let mut second = descriptor(&LEGACY);
    MODERN.store(0, Relaxed);
    LEGACY.store(0, Relaxed);
    let mut reg = Registration::add(&d, port, &mut first)?;
    let old = Legacy::install(&d, &mut second)?;
    expect(scalar(&d, t::TD_EJECT, 1), (0, 0), "Rust eject")?;
    interrupts(1, 1, 4)?;
    expect(
        scalar(&native, t::TD_CHANGESTATE, 0),
        (0, 1),
        "C observes empty",
    )?;
    expect(
        scalar(&d, t::TD_CHANGENUM, 0),
        (0, initial.wrapping_add(1)),
        "eject count",
    )?;
    println!("Rust eject notified both observers. Awaiting SCSIPORT21 replacement.");
    interrupts(2, 2, 240)?; // host inserts another ISO; no I/O submitted to either driver
    disc(&d, b"SCSIPORT21")?;
    expect(
        scalar(&d, t::TD_CHANGENUM, 0),
        (0, initial.wrapping_add(2)),
        "replacement count",
    )?;
    reg.remove()?;
    expect(scalar(&native, t::TD_EJECT, 1), (0, 0), "C eject")?;
    interrupts(2, 3, 4)?; // independent C provider ejected, removed subscriber stays silent
    expect(
        scalar(&d, t::TD_CHANGENUM, 0),
        (0, initial.wrapping_add(3)),
        "external eject count",
    )?;
    drop(old);
    drop(reg);
    drop(native);
    drop(d);
    flush();
    if loaded(c"miggy1200cd-rust.device") {
        return Err("CD device still resident".into());
    }
    println!(
        "PASS Rust eject, idle replacement notification and native C eject, generations +1/+2/+3, removed subscriber silent, final expunge"
    );
    Ok(())
}
