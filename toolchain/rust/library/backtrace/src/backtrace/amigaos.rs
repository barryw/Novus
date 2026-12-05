//! Unwind tables when the build has them, otherwise the bounded native stack scanner.

use core::ffi::c_void;

#[derive(Clone)]
pub struct Frame {
    ip: usize,
    sp: usize,
}

pub unsafe fn trace(callback: &mut dyn FnMut(&super::Frame) -> bool) {
    // A `panic = "unwind"` build carries unwind tables, which give exact frames.
    #[cfg(panic = "unwind")]
    return unwind::trace(&mut |ip, sp| callback(&super::Frame { inner: Frame { ip, sp } }));
    #[cfg(not(panic = "unwind"))]
    crate::sys::capture_callers(|ip, sp| {
        callback(&super::Frame { inner: Frame { ip: ip as usize, sp } })
    });
}

impl Frame {
    pub fn ip(&self) -> *mut c_void { self.ip as *mut c_void }
    pub fn sp(&self) -> *mut c_void { self.sp as *mut c_void }
    pub fn symbol_address(&self) -> *mut c_void { self.ip as *mut c_void }
    pub fn module_base_address(&self) -> Option<*mut c_void> { None }
}
