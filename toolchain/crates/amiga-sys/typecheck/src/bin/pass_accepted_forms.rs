//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn tags(utility: &amiga_sys::Utility, previous: NonNull<t::Gadget>, text: &core::ffi::CStr) -> Option<NonNull<t::TagItem>> {
    let tags = Tags::new()
        .tag(t::GA_Text, text)
        .tag(t::GA_Width, 320u32)
        .tag(t::GA_Immediate, true)
        .tag(t::GA_Previous, previous);
    // SAFETY: compile-only.
    unsafe { utility.CloneTagItems(&tags) }
}

fn pointers(intuition: &Intuition, graphics: &Graphics, window: NonNull<t::Window>, raw: *mut t::Window) {
    let mut text = unsafe { core::mem::zeroed::<t::IntuiText>() };
    // SAFETY: compile-only.
    unsafe {
        let port = (*window.as_ptr()).RPort;
        intuition.PrintIText(port, &text, 0, 0);
        intuition.PrintIText(port, &mut text, 0, 0);
        graphics.ClearEOL(port);
        let cleared: bool = intuition.ClearDMRequest(window);
        let _ = cleared;
        intuition.BeginRefresh(raw);
        intuition.BeginRefresh(Some(window));
        intuition.BeginRefresh(window);
    }
}

fn files(dos: &Dos) -> Result<t::BPTR, amiga_sys::dos::Error> {
    use amiga_sys::dos::{Access, OpenMode, SeekFrom};
    // The reviewed methods need no unsafe.
    let file = dos.Open(c"S:Startup-Sequence", OpenMode::Old)?;
    let mut buffer = [0u8; 16];
    let read: usize = dos.Read(&file, &mut buffer)?;
    let _: i32 = dos.Seek(&file, 0, SeekFrom::Beginning)?;
    dos.Close(file)?;
    let lock = dos.Lock(c"S:", Access::Read)?;
    // SAFETY: compile-only.
    let _: *mut t::FileLock = lock.as_raw().to_ptr();
    if let Some(input) = dos.Input() {
        if let Ok(raw) = dos.SetMode(input) {
            let _: bool = dos.WaitForChar(&raw, 1000) && dos.IsInteractive(&raw);
            let _: amiga_sys::dos::File<'_> = raw.into_file();
        }
    }
    dos.Delay(read as u32);
    Ok(dos.Output().map_or(t::BPTR::NULL, |output| output.as_raw()))
}

fn levels(intuition: &Intuition, exec: &Exec, window: NonNull<t::Window>) {
    if let Some(v39) = intuition.v39() {
        // SAFETY: compile-only.
        unsafe {
            v39.LendMenus(window, None);
            // A level also has every older vector.
            v39.BeginRefresh(window);
        }
    }
    if let Some(v47) = intuition.v47() {
        // SAFETY: compile-only.
        unsafe { v47.IntuitionControlA(core::ptr::null_mut(), &Tags::new()) };
    }
    if let Some(memory) = exec.AllocVec(16, t::MEMF_CLEAR) {
        let _: (*mut u8, usize) = (memory.as_ptr(), memory.len());
    }
    let _: (Option<NonNull<t::Task>>, u32) = (exec.FindTask(None), exec.Wait(0) | exec.SetSignal(0, 0));
    // SAFETY: compile-only.
    let library: Option<NonNull<t::Library>> = unsafe { exec.OpenLibrary(c"utility.library", 37) };
}

fn open() -> Result<(), amiga_sys::OpenError> {
    let dos = Dos::open(37)?;
    let _ = files(&dos);
    let _ = (tags as fn(_, _, _) -> _, pointers as fn(_, _, _, _), levels as fn(_, _, _));
    Ok(())
}

fn main() {
    let _ = open();
}
