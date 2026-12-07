//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn window(intuition: &Intuition, screen: NonNull<t::Screen>, title: &core::ffi::CStr) -> Option<NonNull<t::Window>> {
    let tags = Tags::new()
        .tag(t::WA_Title, title)
        .tag(t::WA_Width, 320u32)
        .tag(t::WA_CloseGadget, true)
        .tag(t::WA_CustomScreen, screen);
    // SAFETY: compile-only.
    unsafe { intuition.OpenWindowTagList(None, &tags) }
}

fn pointers(intuition: &Intuition, graphics: &Graphics, window: NonNull<t::Window>, raw: *mut t::Window) {
    let mut text = unsafe { core::mem::zeroed::<t::IntuiText>() };
    // SAFETY: compile-only.
    unsafe {
        let port = (*window.as_ptr()).RPort;
        intuition.PrintIText(port, &text, 0, 0);
        intuition.PrintIText(port, &mut text, 0, 0);
        graphics.Move(port, 1, 2);
        let active: bool = intuition.ModifyIDCMP(window, t::IDCMP_CLOSEWINDOW);
        let _ = active;
        intuition.CloseWindow(raw);
        intuition.CloseWindow(Some(window));
        intuition.CloseWindow(window);
    }
}

fn files(dos: &Dos) -> t::BPTR {
    // SAFETY: compile-only.
    unsafe {
        let file: t::BPTR = dos.Open(c"S:Startup-Sequence", t::MODE_OLDFILE as i32);
        if !file.is_null() {
            let _: bool = dos.Close(file) != 0;
        }
        let lock = dos.Lock(None, t::ACCESS_READ);
        let _: *mut t::FileLock = lock.to_ptr();
        dos.Output()
    }
}

fn levels(intuition: &Intuition, exec: &Exec, window: NonNull<t::Window>) {
    if let Some(v39) = intuition.v39() {
        // SAFETY: compile-only.
        unsafe {
            v39.SetWindowPointerA(window, None);
            // A level also has every older vector.
            v39.ActivateWindow(window);
        }
    }
    if let Some(v47) = intuition.v47() {
        // SAFETY: compile-only.
        unsafe { v47.SetWindowPointerA(window, &Tags::new()) };
    }
    // SAFETY: compile-only.
    let memory: Option<NonNull<core::ffi::c_void>> = unsafe { exec.AllocVec(16, t::MEMF_CLEAR) };
    if let Some(memory) = memory {
        // SAFETY: compile-only.
        unsafe { exec.FreeVec(memory.as_ptr()) };
    }
}

fn open() -> Result<(), amiga_sys::OpenError> {
    let dos = Dos::open(37)?;
    let _ = files(&dos);
    let _ = (window as fn(_, _, _) -> _, pointers as fn(_, _, _, _), levels as fn(_, _, _));
    Ok(())
}

fn main() {
    let _ = open();
}
