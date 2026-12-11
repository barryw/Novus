//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;
use amiga_sys::expansion::{ConfigBinding, ConfigDev};

fn check(expansion: &Expansion) -> u32 {
    let mut board: Option<ConfigDev<'_>> = None;
    let mut size = 0;
    while let Some(found) = expansion.FindConfigDev(board, -1, -1) {
        size += found.get().cd_BoardSize;
        let raw: NonNull<t::ConfigDev> = found.as_raw();
        // SAFETY: the entry came from the system's list.
        let same = unsafe { ConfigDev::from_raw(expansion, raw) };
        let _ = expansion.FindConfigDev(same, 2011, 1);
        board = Some(found);
    }
    let _ = expansion.FindConfigDev(None, 2011, -1);
    let Some(binding): Option<ConfigBinding<'_>> = expansion.ObtainConfigBinding() else { return size };
    let mut current = t::CurrentBinding {
        cb_ConfigDev: core::ptr::null_mut(),
        cb_FileName: core::ptr::null_mut(),
        cb_ProductString: core::ptr::null_mut(),
        cb_ToolTypes: core::ptr::null_mut(),
    };
    let _: u32 = expansion.GetCurrentBinding(&mut current);
    expansion.ReleaseConfigBinding(binding);
    if let Some(binding) = expansion.ObtainConfigBinding() {
        // SAFETY: compile-only.
        unsafe { binding.into_raw() };
        // SAFETY: into_raw left the lock held by this task.
        drop(unsafe { ConfigBinding::from_raw(expansion) });
    }
    size
}
fn main() {}
