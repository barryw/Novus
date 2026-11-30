//! Thread-local keys stored in each thread's control block.
//!
//! Exec tasks not started by `std` have no block, so their values are not retained.

use crate::ptr::null_mut;
use crate::sync::atomic::{Atomic, AtomicUsize, Ordering};
use crate::sys::thread::{MAX_TLS_KEYS, current_keys};

pub type Key = usize;
pub type Dtor = unsafe extern "C" fn(*mut u8);

const DESTRUCTOR_ROUNDS: usize = 4;

// Key 0 is reserved because `LazyKey` uses it to mean "not created".
static NEXT_KEY: Atomic<usize> = AtomicUsize::new(1);
static mut DESTRUCTORS: [Option<Dtor>; MAX_TLS_KEYS] = [None; MAX_TLS_KEYS];

fn destructor_slot(key: Key) -> *mut Option<Dtor> {
    // SAFETY: keys are checked against the table size when created.
    unsafe { (&raw mut DESTRUCTORS).cast::<Option<Dtor>>().add(key) }
}

pub fn create(destructor: Option<Dtor>) -> Key {
    let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
    if key >= MAX_TLS_KEYS {
        rtabort!("too many thread-local variables");
    }
    // SAFETY: only the thread that received this key writes its slot, before publishing it.
    unsafe { destructor_slot(key).write(destructor) };
    key
}

/// Keys are never reused.
pub unsafe fn destroy(_key: Key) {}

#[inline]
pub unsafe fn set(key: Key, value: *mut u8) {
    if let Some(keys) = current_keys() {
        // SAFETY: `key` came from `create`, so it is inside this thread's table.
        unsafe { keys.cast::<*mut u8>().add(key).write(value) };
    }
}

#[inline]
pub unsafe fn get(key: Key) -> *mut u8 {
    match current_keys() {
        // SAFETY: `key` came from `create`, so it is inside this thread's table.
        Some(keys) => unsafe { keys.cast::<*mut u8>().add(key).read() },
        None => null_mut(),
    }
}

/// Runs this thread's destructors. A destructor can set another value, so this repeats.
pub(crate) unsafe fn run_dtors(keys: *mut [*mut u8; MAX_TLS_KEYS]) {
    let keys = keys.cast::<*mut u8>();
    for _ in 0..DESTRUCTOR_ROUNDS {
        let mut ran = false;
        for key in 1..NEXT_KEY.load(Ordering::Acquire).min(MAX_TLS_KEYS) {
            // SAFETY: the key is inside the table, and only this thread uses its values.
            unsafe {
                let value = keys.add(key).read();
                if value.is_null() {
                    continue;
                }
                if let Some(destructor) = destructor_slot(key).read() {
                    keys.add(key).write(null_mut());
                    destructor(value);
                    ran = true;
                }
            }
        }
        if !ran {
            break;
        }
    }
}
