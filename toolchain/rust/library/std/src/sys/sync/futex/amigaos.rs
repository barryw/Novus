//! Futexes built from one exec signal per waiting thread.
//!
//! Waiters live on their own stacks in a single list protected by `Forbid`.

use crate::ptr::null_mut;
use crate::sync::atomic::{Atomic, Ordering};
use crate::sys::pal::syscall as sys;
use crate::sys::thread::{WaitSignal, break_mask, check_exit, exit_pending};
use crate::time::Duration;

/// An atomic for use as a futex that is at least 32-bits but may be larger
pub type Futex = Atomic<Primitive>;
/// Must be the underlying type of Futex
pub type Primitive = u32;

/// An atomic for use as a futex that is at least 8-bits but may be larger.
pub type SmallFutex = Atomic<SmallPrimitive>;
/// Must be the underlying type of SmallFutex
pub type SmallPrimitive = u32;

const NANOS_PER_TICK: u128 = 20_000_000;

struct Waiter {
    next: *mut Waiter,
    futex: *const Atomic<u32>,
    task: u32,
    mask: u32,
    woken: bool,
}

// Protected by Forbid. A linear scan is fine for the few threads an Amiga can run.
static mut WAITERS: *mut Waiter = null_mut();

unsafe fn enqueue(waiter: *mut Waiter) {
    // SAFETY: the caller holds Forbid, and listed waiters are live.
    unsafe {
        let mut link = &raw mut WAITERS;
        while !(*link).is_null() {
            link = &raw mut (**link).next;
        }
        *link = waiter;
    }
}

unsafe fn unlink(waiter: *mut Waiter) {
    // SAFETY: the caller holds Forbid, and listed waiters are live.
    unsafe {
        let mut link = &raw mut WAITERS;
        while !(*link).is_null() {
            if *link == waiter {
                *link = (*waiter).next;
                return;
            }
            link = &raw mut (**link).next;
        }
    }
}

/// Returns the wait's result once it has been woken or the program is exiting.
unsafe fn wait_result(waiter: *mut Waiter) -> Option<bool> {
    // SAFETY: `waiter` is live on this stack, and Forbid excludes other threads.
    unsafe {
        sys::forbid();
        if (&raw const (*waiter).woken).read_volatile() {
            sys::permit();
            return Some(true);
        }
        if exit_pending() {
            // The stack holding this entry is about to be abandoned.
            unlink(waiter);
            sys::permit();
            check_exit();
            return Some(true);
        }
        sys::permit();
        None
    }
}

pub fn futex_wait(futex: &Atomic<u32>, expected: u32, timeout: Option<Duration>) -> bool {
    check_exit();
    let signal = WaitSignal::acquire();
    if signal.mask() == 0 {
        // No free signal. A spurious wake makes the caller retry.
        return true;
    }
    // SAFETY: FindTask(NULL) has no preconditions.
    let task = unsafe { sys::find_task(0) };
    let mut entry = Waiter { next: null_mut(), futex, task, mask: signal.mask(), woken: false };
    let waiter = &raw mut entry;

    // SAFETY: the entry stays on this stack until it is woken or unlinked below.
    unsafe {
        sys::forbid();
        if futex.load(Ordering::Relaxed) != expected {
            sys::permit();
            return true;
        }
        enqueue(waiter);
        sys::permit();

        let Some(duration) = timeout else {
            loop {
                if let Some(result) = wait_result(waiter) {
                    return result;
                }
                // The main thread also wakes for the user's Ctrl-C. Wait takes the
                // signal, so it is put back for `wait_result` to act on.
                let breaks = break_mask();
                if sys::wait(signal.mask() | breaks) & breaks != 0 {
                    sys::set_signal(breaks, breaks);
                }
            }
        };
        // Poll every 20 ms so signal wakes are observed during a timed wait.
        let mut ticks = duration.as_nanos().div_ceil(NANOS_PER_TICK);
        let timer = if ticks > 0 && !signal.can_delay() {
            Some(crate::sys::time::SleepTimer::new())
        } else {
            None
        };
        loop {
            if let Some(result) = wait_result(waiter) {
                return result;
            }
            if ticks == 0 {
                sys::forbid();
                let woken = (&raw const (*waiter).woken).read_volatile();
                if !woken {
                    unlink(waiter);
                }
                sys::permit();
                return woken;
            }
            if let Some(timer) = &timer {
                timer.sleep(Duration::from_millis(20));
            } else {
                sys::delay(1);
            }
            ticks -= 1;
        }
    }
}

unsafe fn wake(futex: *const Atomic<u32>, limit: usize) -> usize {
    let mut count = 0;
    // SAFETY: the caller holds Forbid, so listed waiters cannot leave while signaled.
    unsafe {
        let mut link = &raw mut WAITERS;
        while !(*link).is_null() && count < limit {
            let waiter = *link;
            if (*waiter).futex == futex {
                *link = (*waiter).next;
                (&raw mut (*waiter).woken).write_volatile(true);
                sys::signal((*waiter).task, (*waiter).mask);
                count += 1;
            } else {
                link = &raw mut (*waiter).next;
            }
        }
    }
    count
}

#[inline]
pub fn futex_wake(futex: &Atomic<u32>) -> bool {
    // SAFETY: Forbid protects the waiter list.
    unsafe {
        sys::forbid();
        let count = wake(futex, 1);
        sys::permit();
        count > 0
    }
}

#[inline]
pub fn futex_wake_all(futex: &Atomic<u32>) {
    // SAFETY: Forbid protects the waiter list.
    unsafe {
        sys::forbid();
        wake(futex, usize::MAX);
        sys::permit();
    }
}
