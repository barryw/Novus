//! Symbol names from the Hunk symbol table `amiga-link` writes beside a program.

use super::{BytesOrWideString, ResolveWhat, SymbolName};
use crate::vec::Vec;
use core::ffi::c_void;

pub unsafe fn resolve(what: ResolveWhat<'_>, cb: &mut dyn FnMut(&super::Symbol)) {
    if let Some((name, addr)) = crate::sys::symbol_name(what.address_or_ip() as usize as u32) {
        cb(&super::Symbol { inner: Symbol { name, addr: addr as usize, _marker: core::marker::PhantomData } });
    }
}

pub struct Symbol<'a> {
    name: Vec<u8>,
    addr: usize,
    _marker: core::marker::PhantomData<&'a i32>,
}

impl Symbol<'_> {
    pub fn name(&self) -> Option<SymbolName<'_>> {
        Some(SymbolName::new(&self.name))
    }

    pub fn addr(&self) -> Option<*mut c_void> {
        Some(self.addr as *mut c_void)
    }

    pub fn filename_raw(&self) -> Option<BytesOrWideString<'_>> {
        None
    }

    pub fn lineno(&self) -> Option<u32> {
        None
    }

    pub fn colno(&self) -> Option<u32> {
        None
    }
}

pub unsafe fn clear_symbol_cache() {}
