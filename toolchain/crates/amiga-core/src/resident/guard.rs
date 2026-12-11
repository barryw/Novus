//! A panic in resident code ends the call it happened in, never the machine.
//!
//! Resident code runs on its caller's task, often inside the caller's
//! `Forbid` or `Disable`, so a panic can neither unwind into Exec nor stop
//! the task. Each place where resident code runs Rust code that may panic
//! runs it through [`catch`], which keeps a record on the stack: where to
//! return to, and the caller's `Disable` and `Forbid` nesting. A panic goes
//! back to the newest record of the task it happened on, gives back any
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
//! Records are anchored per task, so that a task only ever reads its own
//! newest record, which is live while the task is inside it. An interrupt
//! that calls in (`BeginIO` may run in one) stacks its record above those of
//! the task it interrupted and leaves before that task runs on. A task that
//! dies inside a resident call (a CPU exception, or `RemTask` from outside)
//! leaves its anchor taken; a later task at the same address stacks its own
//! records above the dead ones, which only a panic outside every caught call
//! would reach.

use amiga_sys::{exec, exec_base, types as t};
use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::{null_mut, read_volatile};
use core::sync::atomic::{AtomicBool, Ordering};

/// Where a panic returns to: kept on the stack by [`guarded_call`].
#[repr(C, align(4))]
struct Record {
    /// Where `guarded_call` goes on after a panic, with the stack pointer at
    /// this record. Read by [`resume`] at offset zero.
    resume: u32,
    /// The task's record before this one, or null.
    older: *mut Record,
    /// This task's anchor in [`ANCHOR_TABLE`].
    anchor: usize,
    /// The caller's `IDNestCnt` and `TDNestCnt`.
    disable: i8,
    forbid: i8,
}

/// The newest record of one task; free when `newest` is null.
#[derive(Clone, Copy)]
struct Anchor {
    task: *mut t::Task,
    newest: *mut Record,
}

/// Tasks that can be inside caught resident code at once. A call that finds
/// every anchor taken still runs, without a record: should it panic, its
/// task waits for ever instead (see [`recover`]).
// ponytail: fixed table; anchors of tasks that died inside a call stay taken,
// so reclaim those (task in no Exec list) if a resident ever runs out.
const ANCHORS: usize = 32;

/// Anchors of the tasks inside this resident. Changed only under `Disable`,
/// since interrupts call `BeginIO` and `AbortIO`.
static mut ANCHOR_TABLE: [Anchor; ANCHORS] = [Anchor { task: null_mut(), newest: null_mut() }; ANCHORS];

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
    unsafe extern "C" fn run<F: FnOnce() -> R, R>(call: *mut c_void) {
        // SAFETY: `catch` passes its own Call, which outlives this function.
        let call = unsafe { &mut *call.cast::<Call<F, R>>() };
        if let Some(body) = call.call.take() {
            call.result = Some(body());
        }
    }
    let mut call = Call { call: Some(call), result: None };
    // SAFETY: `run` gets the Call above. A panic in `body` leaves `result`
    // empty and the closure taken, so nothing is dropped twice.
    unsafe { guarded_call(run::<F, R>, (&raw mut call).cast()) };
    call.result
}

/// The anchor table as a pointer, which `static mut` allows without a reference.
fn anchors() -> *mut Anchor {
    (&raw mut ANCHOR_TABLE).cast()
}

/// The anchor of `task` that holds a record, if any. Call inside `Disable`.
unsafe fn anchor_of(task: *mut t::Task) -> Option<usize> {
    // SAFETY: the caller holds Disable, so the table holds still.
    (0..ANCHORS).find(|&index| unsafe {
        let anchor = anchors().add(index);
        !(*anchor).newest.is_null() && (*anchor).task == task
    })
}

/// Lists `record` as its task's newest; zero when no anchor is free.
unsafe extern "C" fn enter(record: *mut Record) -> u32 {
    let exec = exec_base();
    // SAFETY: the record is the caller's, on its stack; the table changes
    // only inside Disable. The nesting is read before this Disable.
    unsafe {
        (*record).disable = read_volatile(&raw const (*exec).IDNestCnt);
        (*record).forbid = read_volatile(&raw const (*exec).TDNestCnt);
        exec::Disable(exec);
        let task = (*exec).ThisTask;
        let found = anchor_of(task).or_else(|| (0..ANCHORS).find(|&index| (*anchors().add(index)).newest.is_null()));
        if let Some(index) = found {
            let anchor = anchors().add(index);
            (*record).older = (*anchor).newest;
            (*record).anchor = index;
            (*anchor).task = task;
            (*anchor).newest = record;
        }
        exec::Enable(exec);
        u32::from(found.is_some())
    }
}

/// Unlists `record`, its task's newest, after its call returned.
unsafe extern "C" fn leave(record: *mut Record) {
    let exec = exec_base();
    // SAFETY: `enter` listed the record; calls on one task nest, so it is
    // still the newest of its anchor.
    unsafe {
        exec::Disable(exec);
        (*anchors().add((*record).anchor)).newest = (*record).older;
        exec::Enable(exec);
    }
}

/// Calls `body(context)` with a [`Record`] that a panic in it returns to.
///
/// The record sits below the caller's saved D2-D7/A2-A6, so returning to it
/// restores them as a normal return would. When no anchor is free the body
/// still runs, unlisted; D2, which the body preserves, says so.
#[unsafe(naked)]
unsafe extern "C" fn guarded_call(body: unsafe extern "C" fn(*mut c_void), context: *mut c_void) {
    core::arch::naked_asm!(
        "movem.l %d2-%d7/%a2-%a6,-(%sp)",
        "lea (-{record},%sp),%sp",
        // An absolute address: LLVM encodes a 68020 `(label,%pc)` two bytes short.
        "move.l #2f,(%sp)",
        "move.l %sp,-(%sp)",
        "jsr {enter}",
        "addq.l #4,%sp",
        "move.l %d0,%d2",
        // Above the record: 44 bytes of registers, the return address, body, context.
        "move.l ({context},%sp),-(%sp)",
        "move.l ({body},%sp),%a0",
        "jsr (%a0)",
        "addq.l #4,%sp",
        "tst.l %d2",
        "beq 2f",
        "move.l %sp,-(%sp)",
        "jsr {leave}",
        "addq.l #4,%sp",
        // A panic resumes here with the stack pointer at the record.
        "2:",
        "lea ({record},%sp),%sp",
        "movem.l (%sp)+,%d2-%d7/%a2-%a6",
        "rts",
        record = const size_of::<Record>(),
        context = const size_of::<Record>() + 52,
        body = const size_of::<Record>() + 52,
        enter = sym enter,
        leave = sym leave,
    );
}

/// Continues `guarded_call` after a panic, with the stack at `record`.
#[unsafe(naked)]
unsafe extern "C" fn resume(record: *mut Record) -> ! {
    core::arch::naked_asm!(
        "move.l (4,%sp),%a0",
        "move.l %a0,%sp",
        "move.l (%a0),%a0",
        "jmp (%a0)",
    );
}

/// Ends the current call of this task with a failure: see the module notes.
fn recover() -> ! {
    set_broken();
    let exec = exec_base();
    // SAFETY: the table changes only inside Disable. The newest record of
    // this task is the call the panic happened in, whose frame is live; the
    // frames below it are given up. Permit and Forbid run inside Disable,
    // so no task switch comes between them.
    unsafe {
        exec::Disable(exec);
        let Some(index) = anchor_of((*exec).ThisTask) else {
            // Nothing to return to: code ran outside every caught call.
            // Waiting for ever lets every other task run, whatever this
            // one's Forbid or Disable.
            exec::Enable(exec);
            loop {
                exec::Wait(exec, 0);
            }
        };
        let anchor = anchors().add(index);
        let record = (*anchor).newest;
        (*anchor).newest = (*record).older;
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
