//! A panic in resident code ends the call it happened in, never the machine.
//!
//! Resident code runs on its caller's task, often inside the caller's
//! `Forbid` or `Disable`, so a panic can neither unwind into Exec nor stop
//! the task. Each place where resident code runs Rust code that may panic
//! runs it through [`guarded_call`], by [`catch`] or, for a class method,
//! from the hook entry in `class-llvm.s`. It keeps a record on the stack:
//! where to return to, and the caller's `Disable` and `Forbid` nesting. A panic goes
//! back to the newest record of the stack it happened on, gives back any
//! `Forbid` or `Disable` taken since, and that call fails with its
//! interface's failure value: `OpenLibrary` gets NULL, a request gets
//! `IOERR_ABORTED`, a class method gets zero.
//!
//! The resident is then broken ([`broken`]): it starts no new work, so no
//! more of its code runs on whatever state the panic left half changed,
//! while closing, expunging and disposing still run and give back what
//! others hold. Nothing is unwound: what the failed call held when it
//! panicked (memory it allocated, a semaphore it obtained, values in its
//! frames) stays held.
//!
//! A record is listed nowhere but on its own stack: a panic looks for it up
//! the stack from where it happened, so entering and leaving a call takes no
//! `Forbid` or `Disable`, shares nothing with other tasks, and costs one
//! register save and four stores. A record matches only its own resident's
//! [`resumed`], its own address and its task. An interrupt
//! that calls in (`BeginIO` may run in one) keeps its records on the
//! supervisor stack, apart from those of the task it interrupted. A panic
//! knows only the stack Exec gives the task (`tc_SPLower` to `tc_SPUpper`)
//! and the supervisor stack: on any other, as outside every caught call, the
//! task waits for ever instead (see [`recover`]).

use amiga_sys::{exec, exec_base, types as t};
use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::panic::PanicInfo;
use core::ptr::{null, read_volatile};
use core::sync::atomic::{AtomicBool, Ordering};

/// Where a panic returns to: kept on the stack by [`guarded_call`], live
/// from its call of the body until that call ends either way. Word aligned,
/// as the stack is; 16 bytes keep a long-aligned stack long aligned.
#[repr(C)]
struct Record {
    /// [`resumed`] while the record is live, zero once its call has ended.
    /// Read by [`resume`] at offset zero.
    resume: u32,
    /// The record's own address: with `resume` and `task`, what tells a live
    /// record from other words on the stack.
    this: *const Record,
    /// `ThisTask` when the call began: in an interrupt, the task it interrupted.
    task: *mut t::Task,
    /// The caller's `IDNestCnt` and `TDNestCnt`.
    disable: i8,
    forbid: i8,
    _pad: u16,
}

const _: () = assert!(size_of::<Record>() == 16);

/// Set by the first panic. Resident assembly reads it by name to refuse opens.
#[unsafe(export_name = "__novus_resident_broken")]
static BROKEN: AtomicBool = AtomicBool::new(false);

/// True once code in this resident has panicked; see the module notes.
#[doc(hidden)]
pub fn broken() -> bool {
    BROKEN.load(Ordering::Relaxed)
}

/// Breaks the resident without a panic: for one that must stay loaded, since
/// something it cannot free still runs its code, but must start no work.
pub(super) fn set_broken() {
    BROKEN.store(true, Ordering::Relaxed);
}

/// Runs `call`; `None` when it panicked.
///
/// Nothing `call` holds when it panics is dropped (see the module notes).
#[doc(hidden)]
pub fn catch<R, F: FnOnce() -> R>(call: F) -> Option<R> {
    struct Call<F, R> {
        call: Option<F>,
        result: Option<R>,
    }
    unsafe extern "C" fn run<F: FnOnce() -> R, R>(call: *mut c_void, _: *mut c_void, _: *mut c_void, _: *mut c_void) -> u32 {
        // SAFETY: `catch` passes its own Call, which outlives this function.
        let call = unsafe { &mut *call.cast::<Call<F, R>>() };
        if let Some(body) = call.call.take() {
            call.result = Some(body());
        }
        0
    }
    let mut call = Call { call: Some(call), result: None };
    let unused = core::ptr::null_mut();
    // SAFETY: `run` gets the Call above. A panic in `body` leaves `result`
    // empty and the closure taken, so nothing is dropped twice.
    unsafe { guarded_call(run::<F, R>, (&raw mut call).cast(), unused, unused, unused) };
    call.result
}

/// A function [`guarded_call`] runs: four arguments, a result in D0.
type Body = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;

/// Calls `body(a, b, c, d)` with a [`Record`] that a panic in it returns to.
/// Returns its result in D0 with D1 zero, or after a panic 0 with D1 one:
/// resident assembly calls it by name and reads D1.
///
/// The caller's D2-D7/A2-A6 are saved above the record. A panic returns
/// through [`resumed`], which restores them; a normal return leaves them as
/// `body` preserved them.
#[unsafe(naked)]
#[unsafe(export_name = "__novus_guarded_call")]
unsafe extern "C" fn guarded_call(body: Body, a: *mut c_void, b: *mut c_void, c: *mut c_void, d: *mut c_void) -> u32 {
    core::arch::naked_asm!(
        "movem.l %d2-%d7/%a2-%a6,-(%sp)",
        "lea (-{record},%sp),%sp",
        "move.l 4,%a0",
        "move.l ({this_task},%a0),({task},%sp)",
        "move.b ({id_nest},%a0),({disable},%sp)",
        "move.b ({td_nest},%a0),({forbid},%sp)",
        "move.l %sp,({this},%sp)",
        "move.l #{resumed},(%sp)",
        // Above the record: 44 bytes of registers, the return address, then
        // body and its four arguments. Each push brings the one before it
        // to the same offset.
        "move.l ({last},%sp),-(%sp)",
        "move.l ({last},%sp),-(%sp)",
        "move.l ({last},%sp),-(%sp)",
        "move.l ({last},%sp),-(%sp)",
        "move.l ({last},%sp),%a0",
        "jsr (%a0)",
        "lea (16,%sp),%sp",
        "clr.l (%sp)",
        "moveq #0,%d1",
        "lea ({frame},%sp),%sp",
        "rts",
        record = const size_of::<Record>(),
        last = const size_of::<Record>() + 64,
        frame = const size_of::<Record>() + 44,
        this = const offset_of!(Record, this),
        task = const offset_of!(Record, task),
        disable = const offset_of!(Record, disable),
        forbid = const offset_of!(Record, forbid),
        this_task = const offset_of!(t::ExecBase, ThisTask),
        id_nest = const offset_of!(t::ExecBase, IDNestCnt),
        td_nest = const offset_of!(t::ExecBase, TDNestCnt),
        resumed = sym resumed,
    );
}

/// The end of [`guarded_call`] after a panic, with the stack pointer at the
/// record: ends the record and returns 0 from `guarded_call`, with D1 one.
#[unsafe(naked)]
unsafe extern "C" fn resumed() {
    core::arch::naked_asm!(
        "clr.l (%sp)",
        "moveq #0,%d0",
        "moveq #1,%d1",
        "lea ({record},%sp),%sp",
        "movem.l (%sp)+,%d2-%d7/%a2-%a6",
        "rts",
        record = const size_of::<Record>(),
    );
}

/// Continues `guarded_call` after a panic, with the stack at `record`.
///
/// First clears the frames it gives up, from the stack pointer to the
/// record: a record of another resident there, whose call ends unfinished,
/// would otherwise stay on the stack for a later panic to find.
#[unsafe(naked)]
unsafe extern "C" fn resume(record: *const Record) -> ! {
    core::arch::naked_asm!(
        "move.l (4,%sp),%a0",
        "move.l %a0,%d0",
        "move.l %sp,%a1",
        "1:",
        "move.l %a1,%d1",
        "cmp.l %d0,%d1",
        "bcc 2f",
        "clr.w (%a1)+",
        "bra 1b",
        "2:",
        "move.l %a0,%sp",
        "move.l (%a0),%a0",
        "jmp (%a0)",
    );
}

/// The newest live record on the running stack, or null.
///
/// # Safety
/// `exec` must be Exec's base.
unsafe fn newest(exec: *mut t::ExecBase) -> *const Record {
    let sp: usize;
    // SAFETY: reads the stack pointer only.
    unsafe { core::arch::asm!("move.l %sp,{}", out(reg) sp, options(nomem, nostack, preserves_flags)) };
    // SAFETY: Exec's base and the running task are live; the bounds are
    // read only to choose which stack to look at.
    let (task, top) = unsafe {
        let task = (*exec).ThisTask;
        let within = |low: t::APTR, high: t::APTR| (low as usize..high as usize).contains(&sp);
        if !task.is_null() && within((*task).tc_SPLower, (*task).tc_SPUpper) {
            (task, (*task).tc_SPUpper as usize)
        } else if within((*exec).SysStkLower, (*exec).SysStkUpper) {
            (task, (*exec).SysStkUpper as usize)
        } else {
            return null();
        }
    };
    // Records below the stack pointer are gone; the first live one above it
    // is the newest. A record is word aligned, as the stack pointer is.
    let mut at = (sp + 1) & !1;
    while at + size_of::<Record>() <= top {
        let record = at as *const Record;
        // SAFETY: `at` lies in the stack between the stack pointer and its top.
        let live = unsafe {
            read_volatile(&raw const (*record).resume) == resumed as unsafe extern "C" fn() as usize as u32
                && read_volatile(&raw const (*record).this) == record
                && read_volatile(&raw const (*record).task) == task
        };
        if live {
            return record;
        }
        at += 2;
    }
    null()
}

/// Ends the current call with a failure: see the module notes.
fn recover() -> ! {
    set_broken();
    let exec = exec_base();
    // SAFETY: the newest record of this stack is the call the panic happened
    // in, whose frame is live; the frames below it are given up.
    unsafe {
        let record = newest(exec);
        if record.is_null() {
            // Nothing to return to: code ran outside every caught call.
            // Waiting for ever lets every other task run, whatever this
            // one's Forbid or Disable.
            loop {
                exec::Wait(exec, 0);
            }
        }
        while read_volatile(&raw const (*exec).TDNestCnt) > (*record).forbid {
            exec::Permit(exec);
        }
        while read_volatile(&raw const (*exec).TDNestCnt) < (*record).forbid {
            exec::Forbid(exec);
        }
        while read_volatile(&raw const (*exec).IDNestCnt) > (*record).disable {
            exec::Enable(exec);
        }
        while read_volatile(&raw const (*exec).IDNestCnt) < (*record).disable {
            exec::Disable(exec);
        }
        resume(record)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    recover()
}

/// Code that cannot go on, such as a reference count that overflowed, calls
/// this: it is a panic too.
#[unsafe(no_mangle)]
extern "C" fn abort() -> ! {
    recover()
}
