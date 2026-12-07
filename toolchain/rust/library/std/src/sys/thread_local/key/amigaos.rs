//! Process-wide keys shared by every `std` copy linked into one Amiga Hunk.

pub type Key = usize;
pub type Dtor = unsafe extern "C" fn(*mut u8);
use crate::ptr::with_exposed_provenance_mut;

unsafe extern "C" {
    fn __novus_tls_create(destructor: Option<Dtor>) -> *mut u8;
    fn __novus_tls_get(key: *mut u8) -> *mut u8;
    fn __novus_tls_set(key: *mut u8, value: *mut u8) -> i32;
    fn __novus_tls_register() -> i32;
    fn __novus_tls_run_dtors();
    fn __novus_tls_discard();
    fn __novus_tls_registered() -> i32;
}

pub(crate) fn has_task() -> bool {
    // SAFETY: the process runtime checks its registered Exec task list.
    unsafe { __novus_tls_registered() != 0 }
}

pub(crate) fn register_task() {
    // SAFETY: the process runtime owns registration and its Exec task list.
    if unsafe { __novus_tls_register() } == 0 {
        rtabort!("cannot allocate Amiga thread-local storage");
    }
}

pub(crate) fn discard() {
    // SAFETY: the process runtime removes only the current task's values.
    unsafe { __novus_tls_discard() };
}

pub fn create(destructor: Option<Dtor>) -> Key {
    // Key zero is reserved by LazyKey; the process runtime returns an index plus one.
    let key = unsafe { __novus_tls_create(destructor) }.expose_provenance();
    if key == 0 { rtabort!("cannot allocate Amiga thread-local key"); }
    key
}

/// Keys are never reused.
pub unsafe fn destroy(_key: Key) {}

#[inline]
pub unsafe fn set(key: Key, value: *mut u8) {
    // SAFETY: `key` came from `create`; the runtime holds its record until exit.
    if unsafe { __novus_tls_set(with_exposed_provenance_mut(key), value) } == 0 {
        rtabort!("cannot allocate Amiga thread-local value");
    }
}

#[inline]
pub unsafe fn get(key: Key) -> *mut u8 {
    // SAFETY: `key` came from `create`; the runtime holds its record until exit.
    unsafe { __novus_tls_get(with_exposed_provenance_mut(key)) }
}

pub(crate) fn run_dtors() {
    // SAFETY: only this task uses its values; destructors may set new values.
    unsafe { __novus_tls_run_dtors() };
}
