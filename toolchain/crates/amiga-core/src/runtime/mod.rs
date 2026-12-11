//! `core` and `alloc` runtime for compact AmigaOS programs.
#![doc = include_str!("guide.md")]

use amiga_sys::{dos, exec, exec_base};
use core::alloc::{GlobalAlloc, Layout};
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::null_mut;

struct AmigaAllocator;

#[repr(C)]
struct Header {
    next: *mut Header,
    prev: *mut Header,
    bytes: u32,
    _pad: u32,
}

static mut HEAD: *mut Header = null_mut();
static mut CLEANUP: Option<fn()> = None;

/// Installs process exit cleanup. Optional: the allocator installs it on
/// its first allocation, so heap blocks are given back however the program
/// ends.
pub fn init() {
    unsafe {
        __amiga_at_exit = finish as *const () as usize;
    }
}

/// Registers resource cleanup; heap blocks are freed after it runs.
pub fn register_cleanup(cleanup: fn()) {
    init();
    unsafe {
        CLEANUP = Some(cleanup);
    }
}

fn finish() {
    unsafe {
        if let Some(cleanup) = CLEANUP {
            cleanup();
        }
        let mut header = HEAD;
        HEAD = null_mut();
        while !header.is_null() {
            let next = (*header).next;
            exec::FreeMem(exec_base(), header.cast(), (*header).bytes);
            header = next;
        }
    }
}

// SAFETY: AllocMem returns at least 8-byte aligned blocks.
// shortcut: alignments above 8 fail allocation; add over-alignment when needed.
unsafe impl GlobalAlloc for AmigaAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(bytes) = layout
            .size()
            .checked_add(size_of::<Header>())
            .and_then(|size| u32::try_from(size).ok())
        else {
            return null_mut();
        };
        if layout.align() > 8 {
            return null_mut();
        }
        unsafe {
            let header = exec::AllocMem(exec_base(), bytes, 0).cast::<Header>();
            if header.is_null() {
                return null_mut();
            }
            (*header).bytes = bytes;
            exec::Forbid(exec_base());
            // Heap blocks are freed at exit even if `init` was never called.
            if __amiga_at_exit == 0 {
                __amiga_at_exit = finish as *const () as usize;
            }
            (*header).prev = null_mut();
            (*header).next = HEAD;
            if !HEAD.is_null() {
                (*HEAD).prev = header;
            }
            HEAD = header;
            exec::Permit(exec_base());
            header.cast::<u8>().add(size_of::<Header>())
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        unsafe {
            let header = ptr.sub(size_of::<Header>()).cast::<Header>();
            exec::Forbid(exec_base());
            if !(*header).prev.is_null() {
                (*(*header).prev).next = (*header).next;
            } else {
                HEAD = (*header).next;
            }
            if !(*header).next.is_null() {
                (*(*header).next).prev = (*header).prev;
            }
            exec::Permit(exec_base());
            exec::FreeMem(exec_base(), header.cast(), (*header).bytes);
        }
    }
}

#[global_allocator]
static ALLOCATOR: AmigaAllocator = AmigaAllocator;

unsafe extern "C" {
    #[link_name = "__amiga_exit"]
    fn amiga_exit(code: i32) -> !;
    static mut __amiga_dos_base: u32;
    static mut __amiga_at_exit: usize;
}

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    // A fixed message avoids allocation or another panic while unwinding is unavailable.
    unsafe {
        let base = __amiga_dos_base as dos::Base;
        if !base.is_null() {
            let output = dos::Output(base);
            if !output.is_null() {
                let _ = dos::Write(base, output, b"Rust panic\n".as_ptr().cast(), 11);
            }
        }
    }
    unsafe { amiga_exit(20) }
}
