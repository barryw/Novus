//! timer.device: arithmetic on times, the system time and the E-Clock, and
//! its requests through the device I/O methods of exec.library.

use crate::Check;
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Exec, Timer};
use std::cmp::Ordering;

const UNITS: [Unit; 5] = [Unit::MicroHz, Unit::VBlank, Unit::EClock, Unit::WaitUntil, Unit::WaitEClock];
const ZERO: t::timeval = t::timeval { tv_secs: 0, tv_micro: 0 };
const HOUR: t::timeval = t::timeval { tv_secs: 3600, tv_micro: 0 };

fn micros(tv_micro: u32) -> Command {
    Command::AddRequest(t::timeval { tv_secs: 0, tv_micro })
}

/// A new port, a new request for it, and the unit opened with the request.
fn open(exec: &Exec, unit: Unit) -> Result<DeviceRequest<'_, Unit>, String> {
    let port = exec.CreateMsgPort().ok_or("CreateMsgPort failed")?;
    let request = exec.CreateIORequest(port).ok_or("CreateIORequest failed")?;
    exec.OpenDevice(unit, request).map_err(|error| format!("OpenDevice {unit:?}: error {error}"))
}

/// The E-Clock's count.
fn ticks(timer: &Timer) -> u64 {
    let mut count = t::EClockVal { ev_hi: 0, ev_lo: 0 };
    timer.ReadEClock(&mut count);
    (count.ev_hi as u64) << 32 | count.ev_lo as u64
}

/// Waits for the request's signal until the request has completed.
fn complete(exec: &Exec, request: &DeviceRequest<'_, Unit>) {
    while !exec.CheckIO(request) {
        exec.Wait(request.signal_mask());
    }
}

/// The long request of a unit: an hour, or an hour from now.
fn long(timer: &Timer, unit: Unit) -> Command {
    let mut now = ZERO;
    timer.GetSysTime(&mut now);
    let count = ticks(timer) + 3600 * 700_000;
    match unit {
        Unit::MicroHz | Unit::VBlank => Command::AddRequest(HOUR),
        Unit::WaitUntil => Command::AddRequest(t::timeval { tv_secs: now.tv_secs + 3600, tv_micro: 0 }),
        Unit::EClock => Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: 3600 * 700_000 }),
        Unit::WaitEClock => Command::AddEClock(t::EClockVal { ev_hi: (count >> 32) as u32, ev_lo: count as u32 }),
    }
}

/// One life of a request on `unit`: started, aborted, started again and
/// completed, `cycles` times, then dropped with a command in progress.
fn life(exec: &Exec, timer: &Timer, unit: Unit, cycles: usize) -> Check {
    let aborted = Some(t::IOERR_ABORTED as i8);
    let mut request = open(exec, unit)?;
    let short = if unit.eclock() { Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: 1500 }) } else { micros(2_000) };
    for _ in 0..cycles {
        ensure!(exec.SendIO(&mut request, long(timer, unit)) && request.in_progress() && !exec.CheckIO(&request));
        exec.AbortIO(&request);
        ensure!(exec.WaitIO(&mut request) == aborted && !request.in_progress());
        // UNIT_WAITUNTIL and UNIT_WAITECLOCK take a moment, not a duration: one that has passed.
        let short = match unit {
            Unit::WaitUntil => Command::AddRequest(ZERO),
            Unit::WaitEClock => Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: 0 }),
            _ => short,
        };
        ensure!(exec.SendIO(&mut request, short));
        complete(exec, &request);
        ensure!(exec.WaitIO(&mut request) == Some(0) && exec.WaitIO(&mut request).is_none());
    }
    ensure!(exec.SendIO(&mut request, long(timer, unit)));
    // Dropped in progress: aborted, waited for, closed, deleted.
    Ok(())
}

fn requests(timer: &Timer) -> Check {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    let task = exec.FindTask(None).ok_or("no task")?;
    // SAFETY: the calling task's own structure, read only.
    let allocated_signals = || unsafe { (*task.as_ptr()).tc_SigAlloc };
    let before = allocated_signals();
    let pair = |time: &t::timeval| (time.tv_secs, time.tv_micro);
    let aborted = Some(t::IOERR_ABORTED as i8);
    let rate = ticks_per_second(timer);

    // Every unit opens. An idle request has nothing to check, wait for or abort.
    for unit in UNITS {
        let mut request = open(&exec, unit)?;
        ensure!(request.unit() == unit && request.signal_mask().count_ones() == 1 && allocated_signals() == before | request.signal_mask());
        ensure!(!request.in_progress() && !exec.CheckIO(&request) && exec.WaitIO(&mut request).is_none());
        exec.AbortIO(&request);
        // The device behind the request is the timer, with its vectors.
        ensure!(request.device().as_raw() == timer.as_raw());
        let mut early = ZERO;
        request.device().GetSysTime(&mut early);
        // TR_GETSYSTIME, on any unit.
        ensure!(exec.DoIO(&mut request, Command::GetSysTime) == Some(0) && !request.in_progress());
        let read = request.read().ok_or("an idle request is not read")?;
        ensure!(read.tr_time.tv_micro < 1_000_000 && timer.CmpTime(&read.tr_time, &early) != Some(Ordering::Less));
        ensure!(read.tr_node.io_Error == 0 && read.tr_node.io_Command == t::TR_GETSYSTIME as u16 && read.tr_node.io_Device == timer.as_raw());
        // A command of the other kind of unit is refused, and so are microseconds that are not normalized.
        // `right` is the unit's own: an absolute count for WaitEClock, which a relative one would put in the past once the machine has run an hour.
        let (wrong, right) = (if unit.eclock() { micros(1) } else { long(timer, Unit::EClock) }, long(timer, unit));
        ensure!(!exec.SendIO(&mut request, wrong) && exec.DoIO(&mut request, wrong).is_none() && !request.in_progress());
        ensure!(unit.eclock() || (!exec.SendIO(&mut request, micros(1_000_000)) && exec.DoIO(&mut request, micros(u32::MAX)).is_none()));
        // In progress: nothing else starts, and the request is not read.
        ensure!(exec.SendIO(&mut request, right) && request.in_progress());
        ensure!(!exec.SendIO(&mut request, right) && exec.DoIO(&mut request, Command::GetSysTime).is_none() && request.read().is_none());
        ensure!(!exec.CheckIO(&request) && request.in_progress());
        // The vectors do not need the request.
        ensure!(request.device().ReadEClock(&mut t::EClockVal { ev_hi: 0, ev_lo: 0 }) == rate);
        exec.AbortIO(&request);
        exec.AbortIO(&request);
        ensure!(request.in_progress() && exec.WaitIO(&mut request) == aborted);
        ensure!(!request.in_progress() && exec.WaitIO(&mut request).is_none() && !exec.CheckIO(&request));
        ensure!(request.read().is_some_and(|read| read.tr_node.io_Error == t::IOERR_ABORTED as i8));
        // And it works again afterwards.
        ensure!(exec.DoIO(&mut request, Command::GetSysTime) == Some(0));
    }
    ensure!(allocated_signals() == before);

    // The times are kept. A completed TR_ADDREQUEST leaves a zero time.
    for (unit, micro) in [(Unit::MicroHz, 40_000), (Unit::VBlank, 100_000)] {
        let mut request = open(&exec, unit)?;
        let start = ticks(timer);
        ensure!(exec.DoIO(&mut request, micros(micro)) == Some(0));
        let elapsed = (ticks(timer) - start) * 1_000_000 / rate as u64;
        println!("ndk: timer: {unit:?} {micro} us took {elapsed} us");
        ensure!(elapsed >= micro as u64 / 2 && elapsed < 2_000_000);
        ensure!(request.read().is_some_and(|read| pair(&read.tr_time) == (0, 0) && read.tr_node.io_Error == 0));
        // Started, signalled, taken back.
        let start = ticks(timer);
        ensure!(exec.SendIO(&mut request, micros(micro)));
        complete(&exec, &request);
        ensure!(request.in_progress() && exec.WaitIO(&mut request) == Some(0));
        ensure!((ticks(timer) - start) * 1_000_000 / rate as u64 >= micro as u64 / 2);
    }
    {
        let mut request = open(&exec, Unit::EClock)?;
        let (start, wait) = (ticks(timer), rate / 25);
        ensure!(exec.DoIO(&mut request, Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: wait })) == Some(0));
        let elapsed = ticks(timer) - start;
        println!("ndk: timer: EClock {wait} ticks took {elapsed}");
        ensure!(elapsed >= wait as u64 / 2 && elapsed < 2 * rate as u64);

        let mut request = exec.OpenDevice(Unit::WaitEClock, exec.CloseDevice(request)).map_err(|error| format!("OpenDevice again: error {error}"))?;
        let until = ticks(timer) + wait as u64;
        ensure!(exec.DoIO(&mut request, Command::AddEClock(t::EClockVal { ev_hi: (until >> 32) as u32, ev_lo: until as u32 })) == Some(0));
        ensure!(ticks(timer) >= until && ticks(timer) < until + 2 * rate as u64);
        // A count that has passed completes at once.
        ensure!(exec.DoIO(&mut request, Command::AddEClock(t::EClockVal { ev_hi: 0, ev_lo: 1 })) == Some(0));

        let mut request = exec.OpenDevice(Unit::WaitUntil, exec.CloseDevice(request)).map_err(|error| format!("OpenDevice again: error {error}"))?;
        let (mut until, mut now) = (ZERO, ZERO);
        timer.GetSysTime(&mut until);
        ensure!(timer.AddTime(&mut until, &t::timeval { tv_secs: 0, tv_micro: 60_000 }));
        ensure!(exec.DoIO(&mut request, Command::AddRequest(until)) == Some(0));
        timer.GetSysTime(&mut now);
        ensure!(timer.CmpTime(&now, &until) != Some(Ordering::Less) && now.tv_secs <= until.tv_secs + 2);
        ensure!(exec.DoIO(&mut request, Command::AddRequest(ZERO)) == Some(0));

        // A closed request in progress was aborted first; the request gives its port back, and the port serves another.
        ensure!(exec.SendIO(&mut request, Command::AddRequest(t::timeval { tv_secs: now.tv_secs + 3600, tv_micro: 0 })));
        let closed: IORequest<'_, t::timerequest> = exec.CloseDevice(request);
        let mask = closed.signal_mask();
        let port = exec.DeleteIORequest(closed);
        ensure!(port.signal_mask() == mask && exec.GetMsg(&port).is_none());
        let request = exec.CreateIORequest::<t::timerequest>(port).ok_or("CreateIORequest failed")?;
        let mut request = exec.OpenDevice(Unit::MicroHz, request).map_err(|error| format!("OpenDevice: error {error}"))?;
        ensure!(request.signal_mask() == mask && exec.SendIO(&mut request, Command::AddRequest(HOUR)));

        // Given up in progress and taken on again by the raw vectors' rules.
        // SAFETY: the raw vectors below take it back and the guards take it over again.
        let raw = unsafe { request.into_raw() };
        // SAFETY: the request is open on timer.device and in progress, and its port is this
        // task's; AbortIO and WaitIO take it back. Then it is idle, open on UNIT_MICROHZ, and
        // owned by nothing: the guards take it and its port over.
        let mut request = unsafe {
            ensure!(amiga_sys::exec::CheckIO(exec.as_raw(), raw.as_ptr().cast()).is_null());
            amiga_sys::exec::AbortIO(exec.as_raw(), raw.as_ptr().cast());
            ensure!(amiga_sys::exec::WaitIO(exec.as_raw(), raw.as_ptr().cast()) == t::IOERR_ABORTED as i8);
            DeviceRequest::from_raw(IORequest::from_raw(&exec, raw).ok_or("no memory")?, Unit::MicroHz)
        };
        ensure!(request.as_raw() == raw && request.signal_mask() == mask && !request.in_progress());
        ensure!(exec.DoIO(&mut request, micros(1_000)) == Some(0));
    }
    ensure!(allocated_signals() == before);

    // Requests live and die with free memory unchanged: twice to let the system settle, then
    // twenty times five units, ten cycles each, with free memory watched.
    for unit in UNITS.into_iter().chain(UNITS) {
        life(&exec, timer, unit, 2)?;
    }
    let start = exec.AvailMem(t::MEMF_ANY);
    let mut free = [0u32; 20];
    for free in &mut free {
        for unit in UNITS {
            life(&exec, timer, unit, 10)?;
        }
        *free = exec.AvailMem(t::MEMF_ANY);
    }
    println!("ndk: timer: free before {start}, after each of 20 rounds of 50 cycles: {free:?}");
    ensure!(free.iter().all(|after| *after == start));
    ensure!(allocated_signals() == before);
    Ok(())
}

fn ticks_per_second(timer: &Timer) -> u32 {
    timer.ReadEClock(&mut t::EClockVal { ev_hi: 0, ev_lo: 0 })
}

pub fn check() -> Check {
    {
        let timer = Timer::open().map_err(|error| error.to_string())?;
        let time = |tv_secs, tv_micro| t::timeval { tv_secs, tv_micro };
        let pair = |time: &t::timeval| (time.tv_secs, time.tv_micro);

        let mut sum = time(1, 600_000);
        ensure!(timer.AddTime(&mut sum, &time(2, 700_000)) && pair(&sum) == (4, 300_000));
        ensure!(timer.SubTime(&mut sum, &time(2, 700_000)) && pair(&sum) == (1, 600_000));
        ensure!(timer.AddTime(&mut sum, &time(0, 0)) && pair(&sum) == (1, 600_000));
        ensure!(timer.AddTime(&mut sum, &time(0, 999_999)) && pair(&sum) == (2, 599_999));

        // Microseconds of a million or more are refused and nothing is changed.
        ensure!(!timer.AddTime(&mut sum, &time(0, 1_000_000)) && !timer.SubTime(&mut sum, &time(0, u32::MAX)));
        let mut wrong = time(5, 1_000_000);
        ensure!(!timer.AddTime(&mut wrong, &time(1, 0)) && !timer.SubTime(&mut wrong, &time(1, 0)));
        ensure!(pair(&sum) == (2, 599_999) && pair(&wrong) == (5, 1_000_000));
        ensure!(timer.CmpTime(&wrong, &sum).is_none() && timer.CmpTime(&sum, &wrong).is_none());

        ensure!(timer.CmpTime(&time(2, 0), &time(1, 999_999)) == Some(Ordering::Greater));
        ensure!(timer.CmpTime(&time(1, 5), &time(1, 6)) == Some(Ordering::Less));
        ensure!(timer.CmpTime(&time(7, 7), &time(7, 7)) == Some(Ordering::Equal));
        ensure!(timer.CmpTime(&time(u32::MAX, 0), &time(0, 0)) == Some(Ordering::Greater));

        // The system time is normalized and does not run backwards.
        let (mut first, mut second) = (time(0, u32::MAX), time(0, u32::MAX));
        timer.GetSysTime(&mut first);
        timer.GetSysTime(&mut second);
        ensure!(first.tv_micro < 1_000_000 && second.tv_micro < 1_000_000);
        // A fast processor reads the clock twice within one of its steps.
        ensure!(timer.CmpTime(&second, &first) != Some(Ordering::Less));

        let (mut early, mut late) = (t::EClockVal { ev_hi: 0, ev_lo: 0 }, t::EClockVal { ev_hi: 0, ev_lo: 0 });
        let rate = timer.ReadEClock(&mut early);
        ensure!(rate != 0 && timer.ReadEClock(&mut late) == rate);
        ensure!((late.ev_hi, late.ev_lo) >= (early.ev_hi, early.ev_lo));
        println!("ndk: timer: E-Clock {rate} Hz");
        requests(&timer)
    }
}
