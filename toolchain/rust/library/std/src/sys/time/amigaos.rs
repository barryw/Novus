use crate::sync::atomic::{AtomicU32, Ordering};
use crate::sys::pal::syscall::{self as sys, DateStamp, addr};
use crate::time::Duration;

// AmigaOS counts from 1978-01-01 and stores local time without a zone.
const SECONDS_TO_AMIGA_EPOCH: u64 = 252_460_800;
const UNIX_EPOCH_OFFSET: u64 = u64::MAX / 2;
// Keep room before boot so Instant arithmetic can represent earlier times.
const INSTANT_EPOCH_OFFSET: Duration = Duration::from_secs(u64::MAX / 2);
const SECONDS_PER_DAY: u64 = 86_400;
const TICKS_PER_SECOND: u64 = 50;
const NANOS_PER_TICK: u32 = 20_000_000;

static mut LAST_INSTANT: Duration = Duration::ZERO;

struct EClock {
    port: u32,
    request: u32,
}

impl Drop for EClock {
    fn drop(&mut self) {
        unsafe {
            sys::close_device(self.request);
            sys::delete_io_request(self.request);
            sys::delete_msg_port(self.port);
        }
    }
}

// `ReadEClock` needs only the device base, so one open of timer.device serves
// every task. The request has no reply port: it is never sent.
static CLOCK_BASE: AtomicU32 = AtomicU32::new(0);
static mut CLOCK_REQUEST: u32 = 0;
const CLOCK_REQUEST_SIZE: u32 = 40;

#[inline]
fn clock_base() -> u32 {
    match CLOCK_BASE.load(Ordering::Relaxed) {
        0 => open_clock(),
        base => base,
    }
}

#[cold]
fn open_clock() -> u32 {
    // MEMF_PUBLIC | MEMF_CLEAR
    let request = unsafe { sys::alloc_mem(CLOCK_REQUEST_SIZE, 0x10001) };
    if request == 0 {
        return 0;
    }
    if unsafe { sys::open_device(addr(c"timer.device".as_ptr()), 0, request, 0) } != 0 {
        unsafe { sys::free_mem(request, CLOCK_REQUEST_SIZE) };
        return 0;
    }
    // IORequest.io_Device is at byte offset 20 on 32-bit AmigaOS.
    let base = unsafe { crate::ptr::with_exposed_provenance::<u32>(request as usize + 20).read() };
    // SAFETY: Forbid serializes the first store.
    let lost = unsafe {
        sys::forbid();
        let lost = CLOCK_BASE.load(Ordering::Relaxed) != 0;
        if !lost {
            CLOCK_REQUEST = request;
            CLOCK_BASE.store(base, Ordering::Relaxed);
        }
        sys::permit();
        lost
    };
    if lost {
        unsafe {
            sys::close_device(request);
            sys::free_mem(request, CLOCK_REQUEST_SIZE);
        }
    } else {
        crate::sys::pal::register_exit_handler();
    }
    base
}

/// Closes the shared timer.device request at process exit.
pub(crate) unsafe fn release_clock() {
    // SAFETY: called once by the exit handler, when no other thread remains.
    unsafe {
        if CLOCK_REQUEST != 0 {
            CLOCK_BASE.store(0, Ordering::Relaxed);
            sys::close_device(CLOCK_REQUEST);
            sys::free_mem(CLOCK_REQUEST, CLOCK_REQUEST_SIZE);
            CLOCK_REQUEST = 0;
        }
    }
}

/// E-clock ticks to a duration. The 68020 divides 64 bits by 32 in one
/// instruction; the generic 64-bit division routine takes hundreds. The
/// 68060 traps on that instruction, so code selected for it divides in
/// software.
fn eclock_duration(high: u32, low: u32, frequency: u32) -> Duration {
    // A quotient over 32 bits means more than 136 years of uptime.
    if cfg!(target_feature = "isa-68060") || high >= frequency {
        let ticks = (u64::from(high) << 32) | u64::from(low);
        let frequency = u64::from(frequency);
        return Duration::new(
            ticks / frequency,
            ((ticks % frequency) * 1_000_000_000 / frequency) as u32,
        );
    }
    let (seconds, nanos): (u32, u32);
    // SAFETY: both quotients fit 32 bits: `high < frequency`, and the remainder
    // is below `frequency`, so remainder * 10^9 / frequency is below 10^9.
    unsafe {
        crate::arch::asm!(
            "divu.l {frequency}, {high}:{low}",
            "move.l {low}, {seconds}",
            "move.l {high}, {low}",
            "mulu.l {billion}, {high}:{low}",
            "divu.l {frequency}, {high}:{low}",
            frequency = in(reg_data) frequency,
            billion = in(reg_data) 1_000_000_000u32,
            high = inout(reg_data) high => _,
            low = inout(reg_data) low => nanos,
            seconds = out(reg_data) seconds,
        );
    }
    Duration::new(u64::from(seconds), nanos)
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Instant(Duration);

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct SystemTime(Duration);

pub const UNIX_EPOCH: SystemTime = SystemTime(Duration::from_secs(UNIX_EPOCH_OFFSET));

fn since_amiga_epoch(date: &DateStamp) -> Duration {
    let days = date.days.max(0) as u64;
    let minutes = date.minute.max(0) as u64;
    let ticks = date.tick.max(0) as u64;
    Duration::new(
        days * SECONDS_PER_DAY + minutes * 60 + ticks / TICKS_PER_SECOND,
        (ticks % TICKS_PER_SECOND) as u32 * NANOS_PER_TICK,
    )
}

/// Read once per program. Without locale.library in memory every lookup is a disk
/// search, and concurrent searches from several threads can stall ramlib.
fn gmt_offset_minutes() -> i32 {
    use crate::sync::atomic::AtomicI32;
    static OFFSET: AtomicI32 = AtomicI32::new(i32::MIN);
    match OFFSET.load(Ordering::Relaxed) {
        i32::MIN => {
            let offset = read_gmt_offset_minutes();
            OFFSET.store(offset, Ordering::Relaxed);
            offset
        }
        offset => offset,
    }
}

fn read_gmt_offset_minutes() -> i32 {
    crate::sys::env::without_requesters(|| {
        // Locale.loc_GMTOffset is a signed LONG at byte 64; Date uses negative offsets west of GMT.
        let base = unsafe { sys::open_library(addr(c"locale.library".as_ptr()), 38) };
        if base == 0 {
            return 0;
        }
        let locale = unsafe { sys::open_locale(base) };
        let offset = if locale == 0 {
            0
        } else {
            let value =
                unsafe { crate::ptr::with_exposed_provenance::<i32>(locale as usize + 64).read() };
            unsafe { sys::close_locale(base, locale) };
            value
        };
        unsafe { sys::close_library(base) };
        offset
    })
}

fn current_date() -> DateStamp {
    let mut date = DateStamp::default();
    // SAFETY: `date` is a valid, longword-aligned DateStamp.
    unsafe { sys::date_stamp(addr(&raw mut date)) };
    date
}

fn open_eclock() -> Option<EClock> {
    // TimeRequest is a 32-byte IORequest followed by an 8-byte TimeVal.
    let port = unsafe { sys::create_msg_port() };
    if port == 0 {
        return None;
    }
    let request = unsafe { sys::create_io_request(port, 40) };
    if request == 0 {
        unsafe { sys::delete_msg_port(port) };
        return None;
    }
    let opened = unsafe { sys::open_device(addr(c"timer.device".as_ptr()), 0, request, 0) };
    if opened != 0 {
        unsafe {
            sys::delete_io_request(request);
            sys::delete_msg_port(port);
        }
        return None;
    }
    Some(EClock { port, request })
}

/// Reuses one timer request across timed waits on a bare Exec task.
pub(crate) struct SleepTimer(EClock);

impl SleepTimer {
    pub(crate) fn new() -> SleepTimer {
        SleepTimer(open_eclock().unwrap_or_else(|| rtabort!("timer.device unavailable for sleep")))
    }

    pub(crate) fn sleep(&self, duration: Duration) {
        let mut microseconds = duration.as_nanos().div_ceil(1_000);
        const MAX_MICROSECONDS: u128 = u32::MAX as u128 * 1_000_000;
        while microseconds > 0 {
            let chunk = microseconds.min(MAX_MICROSECONDS);
            // TimeRequest: IORequest command at 28, TimeVal seconds/microseconds at 32/36.
            unsafe {
                crate::ptr::with_exposed_provenance_mut::<u16>(self.0.request as usize + 28)
                    .write(9);
                crate::ptr::with_exposed_provenance_mut::<u32>(self.0.request as usize + 32)
                    .write((chunk / 1_000_000) as u32);
                crate::ptr::with_exposed_provenance_mut::<u32>(self.0.request as usize + 36)
                    .write((chunk % 1_000_000) as u32);
                let error = sys::do_io(self.0.request) as u8 as i8;
                if error != 0 {
                    rtabort!("timer.device sleep failed: {error}");
                }
            }
            microseconds -= chunk;
        }
    }
}

/// Bare Exec tasks must use timer.device; DOS Delay is process-only.
pub(crate) fn sleep_without_dos(duration: Duration) {
    if !duration.is_zero() {
        SleepTimer::new().sleep(duration);
    }
}

impl Instant {
    /// ReadEClock is monotonic across wall-clock changes.
    pub fn now() -> Instant {
        let base = clock_base();
        let mut ticks = [0u32; 2];
        let frequency =
            if base == 0 { 0 } else { unsafe { sys::read_eclock(base, addr(ticks.as_mut_ptr())) } };
        if frequency == 0 {
            panic!("timer.device unavailable for Instant");
        }
        let current = eclock_duration(ticks[0], ticks[1], frequency);
        // SAFETY: interrupts are off around the shared high-water mark.
        unsafe {
            let state = sys::disable();
            if current > LAST_INSTANT {
                LAST_INSTANT = current;
            }
            let value = LAST_INSTANT;
            sys::enable(state);
            Instant(value + INSTANT_EPOCH_OFFSET)
        }
    }

    pub fn checked_sub_instant(&self, other: &Instant) -> Option<Duration> {
        self.0.checked_sub(other.0)
    }

    pub fn checked_add_duration(&self, other: &Duration) -> Option<Instant> {
        Some(Instant(self.0.checked_add(*other)?))
    }

    pub fn checked_sub_duration(&self, other: &Duration) -> Option<Instant> {
        Some(Instant(self.0.checked_sub(*other)?))
    }
}

impl SystemTime {
    pub const MAX: SystemTime = SystemTime(Duration::MAX);

    pub const MIN: SystemTime = SystemTime(Duration::ZERO);

    pub fn now() -> SystemTime {
        SystemTime::from_date(&current_date())
    }

    pub(crate) fn from_date(date: &DateStamp) -> SystemTime {
        let local =
            UNIX_EPOCH.0 + Duration::from_secs(SECONDS_TO_AMIGA_EPOCH) + since_amiga_epoch(date);
        let offset = i64::from(gmt_offset_minutes());
        let difference = Duration::from_secs(offset.unsigned_abs() * 60);
        SystemTime(if offset >= 0 { local - difference } else { local + difference })
    }

    /// Returns `None` for times AmigaOS cannot represent.
    pub(crate) fn to_date(&self) -> Option<DateStamp> {
        let offset = i64::from(gmt_offset_minutes());
        let difference = Duration::from_secs(offset.unsigned_abs() * 60);
        let local = if offset >= 0 {
            self.0.checked_add(difference)?
        } else {
            self.0.checked_sub(difference)?
        };
        let since =
            local.checked_sub(UNIX_EPOCH.0 + Duration::from_secs(SECONDS_TO_AMIGA_EPOCH))?;
        let seconds = since.as_secs();
        let days = i32::try_from(seconds / SECONDS_PER_DAY).ok()?;
        let day_seconds = seconds % SECONDS_PER_DAY;
        let tick = (day_seconds % 60) * TICKS_PER_SECOND
            + u64::from(since.subsec_nanos() / NANOS_PER_TICK);
        Some(DateStamp { days, minute: (day_seconds / 60) as i32, tick: tick as i32 })
    }

    pub fn sub_time(&self, other: &SystemTime) -> Result<Duration, Duration> {
        self.0.checked_sub(other.0).ok_or_else(|| other.0 - self.0)
    }

    pub fn checked_add_duration(&self, other: &Duration) -> Option<SystemTime> {
        Some(SystemTime(self.0.checked_add(*other)?))
    }

    pub fn checked_sub_duration(&self, other: &Duration) -> Option<SystemTime> {
        Some(SystemTime(self.0.checked_sub(*other)?))
    }
}
