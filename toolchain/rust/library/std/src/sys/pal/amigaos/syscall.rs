//! Minimal AmigaOS library calls used by `std`.
//!
//! Vector offsets and register assignments are part of the stable OS ABI.

use crate::mem::size_of;

unsafe extern "C" {
    static __amiga_dos_base: u32;
}

#[inline(always)]
fn exec_base() -> u32 {
    // SAFETY: AmigaOS guarantees a valid ExecBase pointer at address 4.
    unsafe { crate::ptr::with_exposed_provenance::<u32>(4).read_volatile() }
}

/// Interrupt state saved by [`disable`]: ExecBase and the address of `INTENA`.
#[derive(Clone, Copy)]
pub struct Disabled(*mut u8, *mut u16);

/// The `DISABLE` macro of `exec/ables.i`, inline. A library call to `Forbid`
/// or `Disable` costs more than the few instructions a free-list update
/// needs. No OS call may be made before the matching [`enable`].
///
/// # Safety
/// Must be paired with [`enable`], and the code between must be short.
#[inline(always)]
pub unsafe fn disable() -> Disabled {
    let exec: *mut u8;
    let intena: *mut u16;
    // SAFETY: ExecBase is at address 4; byte 294 is `IDNestCnt`.
    unsafe {
        crate::arch::asm!(
            "move.l 4, {exec}",
            "lea 0xdff09a, {intena}",
            "move.w #0x4000, ({intena})",
            "add.b #1, (294,{exec})",
            exec = out(reg_addr) exec,
            intena = out(reg_addr) intena,
        );
    }
    Disabled(exec, intena)
}

/// The `ENABLE` macro of `exec/ables.i`, inline.
///
/// # Safety
/// `state` must come from the matching [`disable`].
#[inline(always)]
pub unsafe fn enable(state: Disabled) {
    // SAFETY: restores the nesting count `disable` raised.
    unsafe {
        crate::arch::asm!(
            "sub.b #1, (294,{exec})",
            "bge 2f",
            "move.w #0xc000, ({intena})",
            "2:",
            exec = in(reg_addr) state.0,
            intena = in(reg_addr) state.1,
        );
    }
}

#[inline(always)]
fn dos_base() -> u32 {
    // SAFETY: the startup object opens dos.library before Rust code runs.
    unsafe { __amiga_dos_base }
}

pub fn dos_version() -> u16 {
    unsafe { library_version(dos_base()).0 }
}

/// Byte offset of `pr_CES` in `struct Process`.
pub const PROCESS_CES: usize = 224;

/// Byte offset of `pr_WindowPtr` in `struct Process`.
pub const PROCESS_WINDOW_PTR: usize = 184;

/// The calling process's error stream. `ErrorOutput` is V47; before that the
/// convention is `pr_CES`, or the output stream when that is null.
///
/// # Safety
/// The caller must be a DOS process.
pub unsafe fn error_stream() -> u32 {
    unsafe {
        if dos_version() >= 47 {
            return error_output();
        }
        let process = find_task(0) as usize;
        match crate::ptr::with_exposed_provenance::<u32>(process + PROCESS_CES).read() {
            0 => output(),
            handle => handle,
        }
    }
}

pub fn exec_version() -> (u16, u16) {
    // SAFETY: ExecBase is an open library.
    unsafe { library_version(exec_base()) }
}

/// Reads `lib_Version` and `lib_Revision`. `base` must be an open library.
pub unsafe fn library_version(base: u32) -> (u16, u16) {
    let version = crate::ptr::with_exposed_provenance::<u16>(base as usize + 20);
    // SAFETY: both words lie inside `struct Library`.
    unsafe { (version.read(), version.add(1).read()) }
}

/// Converts a pointer for an OS call, which takes addresses in integer registers.
#[inline(always)]
pub fn addr<T>(pointer: *const T) -> u32 {
    pointer.expose_provenance() as u32
}

macro_rules! library_functions {
    ($base:ident: $($name:ident = $vector:literal ($($argument:ident: $register:tt),*);)*) => {
        $(
            #[inline]
            pub unsafe fn $name($($argument: u32),*) -> u32 {
                let result: u32;
                // SAFETY: the caller upholds the OS function's contract. Library
                // calls preserve d2-d7/a2-a6, and a6 is restored around the call.
                unsafe {
                    crate::arch::asm!(
                        "move.l %a6, -(%sp)",
                        "move.l {base}, %a6",
                        concat!("jsr (", $vector, ", %a6)"),
                        "move.l (%sp)+, %a6",
                        base = in(reg) $base(),
                        $(in($register) $argument,)*
                        lateout("d0") result,
                        lateout("d1") _,
                        lateout("a0") _,
                        lateout("a1") _,
                    );
                }
                result
            }
        )*
    };
}

library_functions! { exec_base:
    open_library = "-552" (name: "a1", version: "d0");
    close_library = "-414" (library: "a1");
    open_device = "-444" (name: "a0", unit: "d0", request: "a1", flags: "d1");
    close_device = "-450" (request: "a1");
    do_io = "-456" (request: "a1");
    create_io_request = "-654" (port: "a0", size: "d0");
    delete_io_request = "-660" (request: "a0");
    create_msg_port = "-666" ();
    delete_msg_port = "-672" (port: "a0");
    forbid = "-132" ();
    permit = "-138" ();
    alloc_mem = "-198" (size: "d0", requirements: "d1");
    free_mem = "-210" (block: "a1", size: "d0");
    find_task = "-294" (name: "a1");
    type_of_mem = "-534" (address: "a1");
    set_task_pri = "-300" (task: "a1", priority: "d0");
    set_signal = "-306" (new_signals: "d0", mask: "d1");
    wait = "-318" (signals: "d0");
    signal = "-324" (task: "a1", signals: "d0");
    alloc_signal = "-330" (number: "d0");
    free_signal = "-336" (number: "d0");
    put_msg = "-366" (port: "a0", message: "a1");
}

pub unsafe fn read_eclock(base: u32, destination: u32) -> u32 {
    let frequency: u32;
    // SAFETY: caller provides an opened timer.device base and writable EClockVal.
    unsafe {
        crate::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-60, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base,
            in("a0") destination,
            lateout("d0") frequency,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
    frequency
}

pub unsafe fn open_locale(base: u32) -> u32 {
    let locale: u32;
    // SAFETY: base is an opened locale.library; NULL selects the current locale.
    unsafe {
        crate::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-156, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base,
            in("a0") 0u32,
            lateout("d0") locale,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
    locale
}

pub unsafe fn close_locale(base: u32, locale: u32) {
    // SAFETY: locale belongs to the opened locale.library base.
    unsafe {
        crate::arch::asm!(
            "move.l %a6, -(%sp)",
            "move.l {base}, %a6",
            "jsr (-42, %a6)",
            "move.l (%sp)+, %a6",
            base = in(reg) base,
            in("a0") locale,
            lateout("d0") _,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        );
    }
}

library_functions! { dos_base:
    create_new_proc = "-498" (tags: "d1");
    run_command = "-504" (segment: "d1", stack_size: "d2", arguments: "d3", length: "d4");
    cli = "-492" ();
    load_seg = "-150" (name: "d1");
    unload_seg = "-156" (segment: "d1");
    find_segment = "-780" (name: "d1", start: "d2", system: "d3");
    parent_dir = "-210" (lock: "d1");
    lock_dos_list = "-654" (flags: "d1");
    unlock_dos_list = "-660" (flags: "d1");
    find_dos_entry = "-684" (list: "d1", name: "d2", flags: "d3");
    open = "-30" (name: "d1", mode: "d2");
    close = "-36" (file: "d1");
    read = "-42" (file: "d1", buffer: "d2", length: "d3");
    write = "-48" (file: "d1", buffer: "d2", length: "d3");
    input = "-54" ();
    output = "-60" ();
    error_output = "-1134" ();
    is_interactive = "-216" (file: "d1");
    seek = "-66" (file: "d1", position: "d2", mode: "d3");
    delete_file = "-72" (name: "d1");
    rename = "-78" (old_name: "d1", new_name: "d2");
    lock = "-84" (name: "d1", mode: "d2");
    unlock = "-90" (lock: "d1");
    dup_lock = "-96" (lock: "d1");
    same_lock = "-420" (lock1: "d1", lock2: "d2");
    examine = "-102" (lock: "d1", info: "d2");
    ex_next = "-108" (lock: "d1", info: "d2");
    create_dir = "-120" (name: "d1");
    current_dir = "-126" (lock: "d1");
    io_err = "-132" ();
    set_protection = "-186" (name: "d1", mask: "d2");
    date_stamp = "-192" (date: "d1");
    delay = "-198" (ticks: "d1");
    examine_fh = "-390" (file: "d1", info: "d2");
    set_file_date = "-396" (name: "d1", date: "d2");
    name_from_lock = "-402" (lock: "d1", buffer: "d2", length: "d3");
    read_link = "-438" (port: "d1", lock: "d2", path: "d3", buffer: "d4", length: "d5");
    get_program_dir = "-600" ();
    name_from_fh = "-408" (file: "d1", buffer: "d2", length: "d3");
    set_file_size = "-456" (file: "d1", position: "d2", mode: "d3");
    make_link = "-444" (name: "d1", destination: "d2", soft: "d3");
    flush = "-360" (file: "d1");
    do_pkt = "-240" (port: "d1", action: "d2", arg1: "d3", arg2: "d4", arg3: "d5", arg4: "d6", arg5: "d7");
    lock_record = "-270" (file: "d1", offset: "d2", length: "d3", mode: "d4", timeout: "d5");
    unlock_record = "-282" (file: "d1", offset: "d2", length: "d3");
    fault = "-468" (code: "d1", header: "d2", buffer: "d3", length: "d4");
    get_program_name = "-576" (buffer: "d1", length: "d2");
    set_program_name = "-570" (name: "d1");
    set_var = "-900" (name: "d1", buffer: "d2", size: "d3", flags: "d4");
    get_var = "-906" (name: "d1", buffer: "d2", size: "d3", flags: "d4");
    delete_var = "-912" (name: "d1", flags: "d2");
    find_var = "-918" (name: "d1", kind: "d2");
}

#[repr(C, align(4))]
#[derive(Clone, Copy, Default)]
pub struct DateStamp {
    pub days: i32,
    pub minute: i32,
    pub tick: i32,
}

/// DOS requires this structure to be longword aligned.
#[repr(C, align(4))]
pub struct FileInfoBlock {
    pub disk_key: u32,
    pub dir_entry_type: i32,
    pub file_name: [u8; 108],
    pub protection: u32,
    pub entry_type: i32,
    pub size: u32,
    pub num_blocks: i32,
    pub date: DateStamp,
    pub comment: [u8; 80],
    pub owner_uid: u16,
    pub owner_gid: u16,
    pub reserved: [u8; 32],
}

const _: () = assert!(size_of::<FileInfoBlock>() == 260);

impl FileInfoBlock {
    pub fn new() -> Self {
        // SAFETY: every field is a plain integer or integer array.
        unsafe { crate::mem::zeroed() }
    }
}
