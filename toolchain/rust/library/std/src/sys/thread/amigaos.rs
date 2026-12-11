//! `std::thread` on AmigaDOS processes.
//!
//! Each thread is a DOS process because bare exec tasks cannot call dos.library.
//! Threads run from the program's code segment, so every thread must be gone
//! before the startup code returns to AmigaDOS and the segment is unloaded.

use crate::ffi::CStr;
use crate::io::{self, Write};
use crate::mem::{ManuallyDrop, offset_of};
use crate::num::NonZero;
use crate::ptr::{null_mut, with_exposed_provenance, with_exposed_provenance_mut};
use crate::sync::atomic::{Atomic, AtomicI32, AtomicU32, Ordering};
use crate::sys::pal::syscall::{self as sys, addr};
use crate::sys::pal::{RETURN_FAIL, check_stack, prepare_thread};
use crate::sys::stdio::Stderr;
use crate::sys::sync::{futex_wait, futex_wake_all};
use crate::thread::ThreadInit;
use crate::time::Duration;

pub const DEFAULT_MIN_STACK_SIZE: usize = 256 * 1024;

const MIN_STACK_SIZE: usize = 8 * 1024;
const NANOS_PER_TICK: u128 = 20_000_000;
const SLEEP_SLICE_TICKS: u128 = 10;
const EXIT_POLL_TICKS: u32 = 2;
const EXIT_REPORT_TICKS: u32 = 100;
const MAX_REPORTED_THREADS: usize = 8;
const REPORTED_NAME_SIZE: usize = 32;
const SIGBREAKF_CTRL_C: u32 = 1 << 12;
const LN_TYPE: usize = 8;
const LN_PRI: usize = 9;
const LN_NAME: usize = 10;
const NT_PROCESS: u8 = 13;
const TC_USER_DATA: usize = 88;
const PR_MSG_PORT: usize = 92;
const PR_CES: usize = 224;
const TAG_DONE: u32 = 0;
const NP_ENTRY: u32 = 0x8000_03EB;
const NP_INPUT: u32 = 0x8000_03EC;
const NP_OUTPUT: u32 = 0x8000_03ED;
const NP_CLOSE_INPUT: u32 = 0x8000_03EE;
const NP_CLOSE_OUTPUT: u32 = 0x8000_03EF;
const NP_ERROR: u32 = 0x8000_03F0;
const NP_CLOSE_ERROR: u32 = 0x8000_03F1;
const NP_STACK_SIZE: u32 = 0x8000_03F3;
const NP_NAME: u32 = 0x8000_03F4;
const NP_COPY_VARS: u32 = 0x8000_03F9;
const NP_CLI: u32 = 0x8000_03FA;

/// One thread's state, reachable through `tc_UserData`.
#[repr(C)]
struct Control {
    // First, so the start message's address is also this block's address.
    message: [u16; 10],
    task: u32,
    // The startup object's trap handler reads this at a fixed offset.
    stack_pointer: u32,
    entry: unsafe extern "C" fn(u32, *mut Control),
    signal: i32,
    finished: Atomic<u32>,
    references: Atomic<u32>,
    next: *mut Control,
    previous: *mut Control,
    init: Option<Box<ThreadInit>>,
    /// What a `std` call has changed in this thread's process for its length.
    changed: Changed,
}

/// Settings of a thread's process that a `std` call changes for its length,
/// as they were before it. Each is put back by the call when it returns, and
/// by [`put_back`] when the thread ends inside the call: when the program
/// ends on the main thread, whose process is the Shell's for a command, and
/// when a worker leaves. Only the thread itself reads or changes its record.
#[derive(Clone, Copy)]
pub(crate) struct Changed {
    /// `pr_WindowPtr`, which `without_requesters` sets to -1.
    pub(crate) window: Option<u32>,
    /// The current directory a scoped `CurrentDir` replaced, and whether the
    /// lock it made current is the scope's to unlock.
    pub(crate) directory: Option<(u32, bool)>,
}

impl Changed {
    const NONE: Changed = Changed { window: None, directory: None };
}

const _: () = assert!(offset_of!(Control, stack_pointer) == 24);
const _: () = assert!(offset_of!(Control, entry) == 28);

impl Control {
    const fn new() -> Control {
        Control {
            message: [0; 10],
            task: 0,
            stack_pointer: 0,
            entry: thread_main,
            signal: -1,
            finished: AtomicU32::new(0),
            references: AtomicU32::new(2),
            next: null_mut(),
            previous: null_mut(),
            init: None,
            changed: Changed::NONE,
        }
    }
}

unsafe extern "C" {
    fn __amiga_exit(code: i32) -> !;
    fn __amiga_thread_entry();
    fn __amiga_thread_leave(stack_pointer: u32) -> !;
    static __amiga_main_task: u32;
    fn abort() -> !;
}

// MAIN is written once during startup. LIVE is protected by Forbid.
static mut MAIN: Control = Control::new();
static mut MAIN_USER_DATA: u32 = 0;
/// A signal the main thread borrowed for one wait, freed by [`shutdown_main`]
/// if the program ends during the wait: the Shell's process would lose it.
/// Only the main thread uses it.
static mut MAIN_BORROWED_SIGNAL: i32 = -1;
static mut LIVE: *mut Control = null_mut();
static EXIT_REQUESTED: Atomic<u32> = AtomicU32::new(0);
static EXIT_CODE: Atomic<i32> = AtomicI32::new(0);
static MAIN_EXITING: Atomic<u32> = AtomicU32::new(0);
static MAIN_SENT_BREAK: Atomic<u32> = AtomicU32::new(0);
/// Whether Ctrl-C ends the program. See `std::os::amigaos::process::set_break_exit`.
static BREAK_EXITS: Atomic<u32> = AtomicU32::new(1);
/// Exit code AmigaDOS commands use after a break.
const RETURN_WARN: i32 = 5;

unsafe fn read_long(address: usize) -> u32 {
    // SAFETY: the caller passes the address of a live OS structure field.
    unsafe { with_exposed_provenance::<u32>(address).read() }
}

fn signal_mask(signal: i32) -> u32 {
    if signal >= 0 { 1 << signal } else { 0 }
}

fn allocate_signal() -> i32 {
    // SAFETY: -1 asks exec for any free signal. The result is a signed byte.
    i32::from(unsafe { sys::alloc_signal(u32::MAX) } as u8 as i8)
}

pub(crate) fn main_task() -> u32 {
    // SAFETY: startup writes this once before it calls Rust main.
    unsafe { __amiga_main_task }
}

pub(crate) fn is_worker() -> bool {
    let main = main_task();
    // SAFETY: FindTask(NULL) has no preconditions.
    main != 0 && unsafe { sys::find_task(0) } != main
}

/// Whether the caller is the program's main task, whose process outlives the
/// program when it is a Shell command.
pub(crate) fn is_main() -> bool {
    let main = main_task();
    // SAFETY: FindTask(NULL) has no preconditions.
    main != 0 && unsafe { sys::find_task(0) } == main
}

/// The calling thread's record of [`Changed`] settings; null for a task
/// `std` did not start, whose changes are not recorded.
pub(crate) fn changed() -> *mut Changed {
    let control = current_control();
    if control.is_null() {
        return null_mut();
    }
    // SAFETY: a non-null control is the calling thread's live block.
    unsafe { &raw mut (*control).changed }
}

/// Puts back in the calling thread's process what a call it ends inside
/// changed. Only a process records changes, so DOS can be called.
///
/// # Safety
/// `changed` must be the calling thread's record.
unsafe fn put_back(changed: *mut Changed) {
    // SAFETY: as the caller promises; the locks are the ones the record names.
    unsafe {
        if let Some((previous, owned)) = (*changed).directory.take() {
            let replaced = sys::current_dir(previous);
            if owned {
                sys::unlock(replaced);
            }
        }
        if let Some(window) = (*changed).window.take() {
            let process = sys::find_task(0) as usize;
            with_exposed_provenance_mut::<u32>(process + sys::PROCESS_WINDOW_PTR).write_volatile(window);
        }
    }
}

/// Puts back what a call the main thread ended inside changed in its
/// process. Called once by the exit path, on the main task.
pub(crate) fn put_back_main() {
    // SAFETY: the exit path runs on the main task, after every other thread
    // has stopped, so MAIN is this task's block and nothing else uses it.
    unsafe {
        let main = &raw mut MAIN;
        if (*main).task != 0 && (*main).task == sys::find_task(0) {
            put_back(&raw mut (*main).changed);
        }
    }
}

fn current_control() -> *mut Control {
    // SAFETY: compare tc_UserData with this std copy's controls before dereferencing.
    unsafe {
        let task = sys::find_task(0);
        if (*(&raw const MAIN)).task == 0 && task == main_task() {
            init_main();
        }
        let control = read_long(task as usize + TC_USER_DATA) as usize;
        let control = with_exposed_provenance_mut::<Control>(control);
        if control == &raw mut MAIN && (*control).task == task {
            return control;
        }
        sys::forbid();
        let mut owned = LIVE;
        while !owned.is_null() && owned != control {
            owned = (*owned).next;
        }
        sys::permit();
        if !owned.is_null() && (*owned).task == task { control } else { null_mut() }
    }
}

/// The current thread's name for diagnostics.
pub(crate) fn current_name() -> &'static [u8] {
    if !is_worker() {
        return b"main";
    }
    // SAFETY: a running task's node name stays valid until the task ends.
    unsafe {
        let task = sys::find_task(0) as usize;
        match read_long(task + LN_NAME) as usize {
            0 => b"unnamed",
            name => CStr::from_ptr(with_exposed_provenance(name)).to_bytes(),
        }
    }
}

/// The signal a task waits on. Exec tasks not started by `std` borrow one for each wait.
pub(crate) struct WaitSignal {
    mask: u32,
    temporary: Option<u32>,
}

impl WaitSignal {
    pub(crate) fn acquire() -> WaitSignal {
        let control = current_control();
        // SAFETY: a non-null result is this thread's live control block.
        if !control.is_null() && unsafe { (*control).signal } >= 0 {
            return WaitSignal { mask: signal_mask(unsafe { (*control).signal }), temporary: None };
        }
        match allocate_signal() {
            number if number < 0 => WaitSignal { mask: 0, temporary: None },
            number => {
                // SAFETY: only the main thread uses this. A wait inside a wait
                // is not recorded: its own Drop frees it before the outer ends.
                if is_main() && unsafe { MAIN_BORROWED_SIGNAL } < 0 {
                    unsafe { MAIN_BORROWED_SIGNAL = number };
                }
                WaitSignal { mask: signal_mask(number), temporary: Some(number as u32) }
            }
        }
    }

    pub(crate) fn mask(&self) -> u32 {
        self.mask
    }

    /// Bare exec tasks cannot call dos.library's `Delay`.
    pub(crate) fn can_delay(&self) -> bool {
        is_dos_process()
    }
}

pub(crate) fn is_dos_process() -> bool {
    // SAFETY: FindTask(NULL) returns the current live task; ln_Type is byte 8.
    let task = unsafe { sys::find_task(0) };
    unsafe { with_exposed_provenance::<u8>(task as usize + LN_TYPE).read() == NT_PROCESS }
}

impl Drop for WaitSignal {
    fn drop(&mut self) {
        if let Some(number) = self.temporary {
            // SAFETY: this signal was allocated by `acquire` and no waker can
            // still use it; only the main thread uses the borrowed record.
            unsafe {
                if is_main() && MAIN_BORROWED_SIGNAL == number as i32 {
                    MAIN_BORROWED_SIGNAL = -1;
                }
                sys::set_signal(0, self.mask);
                sys::free_signal(number);
            }
        }
    }
}

/// Sets up the main thread. Shell commands share the Shell's process, so its
/// `tc_UserData` is saved and restored by [`shutdown_main`].
pub(crate) unsafe fn init_main() {
    // SAFETY: first called on the main thread, before any other thread exists.
    unsafe {
        let main = &raw mut MAIN;
        if (*main).task != 0 {
            return;
        }
        crate::sys::pal::register_exit_handler();
        let task = sys::find_task(0);
        if task != main_task() {
            rtabort!("Amiga main thread initialized from worker");
        }
        (*main).task = task;
        crate::sys::thread_local::key::register_task();
        (*main).signal = allocate_signal();
        MAIN_USER_DATA = read_long(task as usize + TC_USER_DATA);
        with_exposed_provenance_mut::<u32>(task as usize + TC_USER_DATA)
            .write(main.expose_provenance() as u32);
    }
}

/// Returns the main thread's process to the state the Shell gave it.
pub(crate) fn shutdown_main() {
    // SAFETY: called once at exit, after every other thread has ended.
    unsafe {
        // A signal borrowed for a wait the program ended inside: the Shell's
        // process would lose the bit for good.
        if MAIN_BORROWED_SIGNAL >= 0 {
            sys::set_signal(0, signal_mask(MAIN_BORROWED_SIGNAL));
            sys::free_signal(MAIN_BORROWED_SIGNAL as u32);
            MAIN_BORROWED_SIGNAL = -1;
        }
        let main = &raw mut MAIN;
        let task = (*main).task;
        if task == 0 {
            return;
        }
        if MAIN_SENT_BREAK.load(Ordering::Relaxed) != 0 {
            sys::set_signal(0, SIGBREAKF_CTRL_C);
        }
        with_exposed_provenance_mut::<u32>(task as usize + TC_USER_DATA).write(MAIN_USER_DATA);
        if (*main).signal >= 0 {
            sys::set_signal(0, signal_mask((*main).signal));
            sys::free_signal((*main).signal as u32);
            (*main).signal = -1;
        }
    }
}

/// Sends Ctrl-C to every other thread and wakes any blocked in `std`.
fn wake_threads() {
    // SAFETY: Forbid keeps the list and its tasks alive while they are signaled.
    unsafe {
        sys::forbid();
        let current = sys::find_task(0);
        let mut control = LIVE;
        while !control.is_null() {
            if (*control).task != current {
                sys::signal((*control).task, SIGBREAKF_CTRL_C | signal_mask((*control).signal));
            }
            control = (*control).next;
        }
        let main = &raw const MAIN;
        if (*main).task != 0 && (*main).task != current {
            MAIN_SENT_BREAK.store(1, Ordering::Relaxed);
            sys::signal((*main).task, SIGBREAKF_CTRL_C | signal_mask((*main).signal));
        }
        sys::permit();
    }
}

fn request_exit(code: i32) {
    // SAFETY: Forbid makes the first request's code and flag visible together.
    unsafe {
        sys::forbid();
        if EXIT_REQUESTED.load(Ordering::Relaxed) == 0 {
            EXIT_CODE.store(code, Ordering::Relaxed);
            EXIT_REQUESTED.store(1, Ordering::Release);
        }
        sys::permit();
    }
    wake_threads();
}

pub(crate) fn set_break_exit(enabled: bool) -> bool {
    BREAK_EXITS.swap(enabled as u32, Ordering::Relaxed) != 0
}

/// `SIGBREAKF_CTRL_C` if Ctrl-C would end the program from this thread now, else zero.
/// AmigaOS delivers a user's Ctrl-C to the main thread only.
#[inline]
pub(crate) fn break_mask() -> u32 {
    let main = main_task();
    // SAFETY: FindTask(NULL) has no preconditions.
    if BREAK_EXITS.load(Ordering::Relaxed) != 0
        && MAIN_EXITING.load(Ordering::Relaxed) == 0
        && main != 0
        && unsafe { sys::find_task(0) } == main
    {
        SIGBREAKF_CTRL_C
    } else {
        0
    }
}

/// Whether the user's Ctrl-C is waiting on this thread. AmigaOS cannot interrupt a
/// program, so `std` looks for the signal wherever it blocks or does DOS I/O.
#[inline]
fn break_pending() -> bool {
    let mask = break_mask();
    // SAFETY: SetSignal with an empty mask only reads this task's signals.
    mask != 0 && unsafe { sys::set_signal(0, 0) } & mask != 0
}

/// Ends the program if the user's Ctrl-C is waiting on this thread.
#[inline]
pub(crate) fn check_break() {
    if EXIT_REQUESTED.load(Ordering::Relaxed) == 0 && break_pending() {
        leave_for_exit();
    }
}

/// Whether this thread must stop. The main thread ignores this once it is exiting.
#[inline]
pub(crate) fn exit_pending() -> bool {
    if EXIT_REQUESTED.load(Ordering::Acquire) != 0 {
        MAIN_EXITING.load(Ordering::Acquire) == 0 || is_worker()
    } else {
        break_pending()
    }
}

/// Ends this thread, or the program on the main thread, if an exit is pending.
#[inline]
pub(crate) fn check_exit() {
    if exit_pending() {
        leave_for_exit();
    }
}

#[cold]
fn leave_for_exit() -> ! {
    if is_worker() {
        // SAFETY: this is a worker, and it holds no reference needed after it ends.
        unsafe { leave_worker() }
    }
    if EXIT_REQUESTED.load(Ordering::Acquire) == 0 {
        // The user's Ctrl-C. Take the signal so the Shell does not see it again.
        // SAFETY: clearing one of this task's own signals has no preconditions.
        unsafe { sys::set_signal(0, SIGBREAKF_CTRL_C) };
        let _ = crate::io::Write::write_all(&mut crate::sys::stdio::Stderr::new(), b"***Break\n");
        // SAFETY: only the main thread sees a break.
        unsafe { __amiga_exit(RETURN_WARN) }
    }
    // SAFETY: only the main thread reaches the startup object's exit path.
    unsafe { __amiga_exit(EXIT_CODE.load(Ordering::Acquire)) }
}

/// Ends the program. A worker cannot run the exit path on its own stack, so it
/// asks the main thread to do so and then stops.
pub(crate) fn exit_program(code: i32) -> ! {
    if is_worker() {
        request_exit(code);
        // SAFETY: this is a worker, and destructors are skipped as in any process exit.
        unsafe { leave_worker() }
    }
    // SAFETY: only the main thread reaches the startup object's exit path.
    unsafe { __amiga_exit(code) }
}

/// Called after a crash report. Returning lets the main thread run the normal exit.
pub(crate) fn after_crash() {
    if is_worker() {
        // SAFETY: startup dispatches abort to the std copy owning this worker.
        unsafe { abort() }
    }
}

pub(crate) unsafe extern "C" fn abort_owned_worker() {
    // SAFETY: Forbid keeps every instance's worker list stable during lookup.
    unsafe {
        sys::forbid();
        let current = sys::find_task(0);
        let mut control = LIVE;
        let mut owned = false;
        while !control.is_null() {
            if (*control).task == current {
                owned = true;
                break;
            }
            control = (*control).next;
        }
        sys::permit();
        if owned {
            exit_program(RETURN_FAIL);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sync::atomic::{AtomicUsize, Ordering};

    static TLS_DROPS: AtomicUsize = AtomicUsize::new(0);

    struct Tracked;

    impl Drop for Tracked {
        fn drop(&mut self) {
            TLS_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    crate::thread_local! {
        static LOCAL_TLS: crate::cell::RefCell<Option<Tracked>> = crate::cell::RefCell::new(None);
    }
    crate::realstd::thread_local! {
        static LINKED_TLS: crate::realstd::cell::RefCell<Option<Tracked>> = crate::realstd::cell::RefCell::new(None);
    }

    #[test]
    fn linked_std_copies_destroy_both_thread_locals() {
        let before = TLS_DROPS.load(Ordering::SeqCst);
        crate::realstd::thread::spawn(|| {
            LOCAL_TLS.with(|value| *value.borrow_mut() = Some(Tracked));
            LINKED_TLS.with(|value| *value.borrow_mut() = Some(Tracked));
        })
        .join()
        .unwrap();
        assert_eq!(TLS_DROPS.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn abort_worker_uses_owning_runtime() {
        const TEST: &str = "sys::thread::amigaos::tests::abort_worker_uses_owning_runtime";
        const CHILD: &str = "NOVUS_ABORT_WORKER_TEST";
        if crate::realstd::env::var_os(CHILD).is_none() {
            let status = crate::realstd::process::Command::new(
                crate::realstd::env::current_exe().unwrap(),
            )
            .args(["--exact", TEST])
            .env(CHILD, "1")
            .status()
            .unwrap();
            assert_eq!(status.code(), Some(super::RETURN_FAIL));
            return;
        }

        let barrier = crate::realstd::sync::Arc::new(crate::realstd::sync::Barrier::new(2));
        let worker_barrier = barrier.clone();
        let worker = crate::realstd::thread::spawn(move || {
            worker_barrier.wait();
            crate::realstd::process::abort();
        });
        // Register second linked std after first copy owns worker.
        crate::sys::pal::register_exit_handler();
        barrier.wait();
        worker.join().unwrap();
        panic!("worker abort returned");
    }
}

unsafe fn leave_worker() -> ! {
    // SAFETY: the saved stack pointer belongs to this thread's entry frame.
    unsafe {
        let control = current_control();
        if control.is_null() {
            // An exec task not started by `std` has no frame to return to.
            loop {
                sys::wait(0);
            }
        }
        let stack_pointer = (*control).stack_pointer;
        // Its process ends with it, but a lock a call replaced would be left held.
        put_back(&raw mut (*control).changed);
        crate::sys::thread_local::key::discard();
        finish_thread(control);
        __amiga_thread_leave(stack_pointer)
    }
}

unsafe fn release(control: *mut Control) {
    // SAFETY: the caller owns one of the block's two references.
    unsafe {
        if (*control).references.fetch_sub(1, Ordering::AcqRel) == 1 {
            drop(Box::from_raw(control));
        }
    }
}

/// Marks this thread finished. Forbid stays set so nothing can unload the program's
/// code until AmigaDOS has removed this process.
unsafe fn finish_thread(control: *mut Control) {
    // SAFETY: `control` is the current thread's live block and is in the list.
    unsafe {
        sys::forbid();
        let (next, previous) = ((*control).next, (*control).previous);
        if previous.is_null() {
            LIVE = next;
        } else {
            (*previous).next = next;
        }
        if !next.is_null() {
            (*next).previous = previous;
        }
        (*control).finished.store(1, Ordering::Release);
        futex_wake_all(&(*control).finished);
        release(control);
    }
}

unsafe extern "C" fn thread_main(stack_pointer: u32, control: *mut Control) {
    // SAFETY: the startup object took the control block from this process's port.
    unsafe {
        let task = sys::find_task(0);
        (*control).stack_pointer = stack_pointer;
        (*control).signal = allocate_signal();
        with_exposed_provenance_mut::<u32>(task as usize + TC_USER_DATA)
            .write(control.expose_provenance() as u32);
        crate::sys::thread_local::key::register_task();
        prepare_thread(task, main_task());

        if let Some(init) = (*control).init.take() {
            let start = init.init();
            start();
        }
        crate::sys::thread_local::key::run_dtors();
        check_stack(false);
        finish_thread(control);
    }
}

pub struct Thread {
    control: *mut Control,
}

// SAFETY: the control block's shared fields are atomics or protected by Forbid.
unsafe impl Send for Thread {}
// SAFETY: as above.
unsafe impl Sync for Thread {}

impl Thread {
    // unsafe: see thread::Builder::spawn_unchecked for safety requirements
    pub unsafe fn new(stack: usize, init: Box<ThreadInit>) -> io::Result<Thread> {
        let is_process = is_dos_process();
        if is_process {
            crate::sys::paths::init_current_exe();
        }
        // AmigaDOS copies the name, so the pointer only needs to last for this call.
        let name = init.handle.cname().map_or(addr(c"Rust thread".as_ptr()), |name| addr(name.as_ptr()));
        let control = Box::into_raw(Box::new(Control::new()));
        // SAFETY: `control` is unshared until the start message is sent. Inherited
        // stream handles stay owned by the caller because the close tags are false.
        unsafe {
            (*control).init = Some(init);
            // No copy of the local variables: `std::env` gives every thread the
            // program's, and dos.library 47 loses the new process and its stack
            // when it cannot make the copy (toolchain/OS_DEFECTS.md).
            let mut tags: [[u32; 2]; 12] = [
                [NP_ENTRY, __amiga_thread_entry as unsafe extern "C" fn() as usize as u32],
                [NP_NAME, name],
                [NP_STACK_SIZE, stack.max(MIN_STACK_SIZE) as u32],
                [NP_CLI, 0],
                [NP_COPY_VARS, 0],
                [NP_INPUT, 0],
                [NP_CLOSE_INPUT, 0],
                [NP_OUTPUT, 0],
                [NP_CLOSE_OUTPUT, 0],
                [NP_ERROR, 0],
                [NP_CLOSE_ERROR, 0],
                [TAG_DONE, 0],
            ];
            if is_process {
                let current = sys::find_task(0) as usize;
                tags[5][1] = sys::input();
                tags[7][1] = sys::output();
                tags[9][1] = read_long(current + PR_CES);
            } else {
                // CreateNewProc uses NIL: streams and no inherited DOS locks for Tasks.
                tags[5] = [TAG_DONE, 0];
            }
            let process = sys::create_new_proc(addr(tags.as_ptr()));
            if process == 0 {
                drop(Box::from_raw(control));
                return Err(io::const_error!(
                    io::ErrorKind::OutOfMemory,
                    "cannot create a DOS process",
                ));
            }
            (*control).task = process;
            sys::forbid();
            (*control).next = LIVE;
            if !LIVE.is_null() {
                (*LIVE).previous = control;
            }
            LIVE = control;
            sys::permit();
            sys::put_msg(process + PR_MSG_PORT as u32, control.expose_provenance() as u32);
        }
        Ok(Thread { control })
    }

    pub fn join(self) {
        let this = ManuallyDrop::new(self);
        // SAFETY: this handle owns a reference, so the block outlives the wait.
        unsafe {
            while (*this.control).finished.load(Ordering::Acquire) == 0 {
                futex_wait(&(*this.control).finished, 0, None);
            }
            release(this.control);
        }
        check_exit();
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        // SAFETY: this handle owns one reference and gives it up once.
        unsafe { release(self.control) };
    }
}

fn report_waiting_threads() {
    let mut names = [[0u8; REPORTED_NAME_SIZE]; MAX_REPORTED_THREADS];
    let mut count = 0;
    // SAFETY: Forbid keeps the list and task names alive while they are copied.
    unsafe {
        sys::forbid();
        let mut control = LIVE;
        while !control.is_null() && count < MAX_REPORTED_THREADS {
            let name = read_long((*control).task as usize + LN_NAME) as usize;
            if name != 0 {
                let name = CStr::from_ptr(with_exposed_provenance(name)).to_bytes();
                let length = name.len().min(REPORTED_NAME_SIZE - 1);
                names[count][..length].copy_from_slice(&name[..length]);
            }
            count += 1;
            control = (*control).next;
        }
        sys::permit();
    }
    let mut output = Stderr::new();
    for name in &names[..count] {
        let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len());
        let _ = output.write_all(b"*** Waiting for thread \"");
        let _ = output.write_all(&name[..end]);
        let _ = output.write_all(b"\" to stop. The program cannot exit until it does.\n");
    }
}

/// Stops every other thread before the program's code can be unloaded.
/// AmigaOS has no safe way to kill a process, so this waits as long as it takes.
pub(crate) fn stop_other_threads() {
    MAIN_EXITING.store(1, Ordering::Release);
    // SAFETY: LIVE is read volatile because finishing threads update it under Forbid.
    unsafe {
        if (&raw const LIVE).read_volatile().is_null() {
            return;
        }
        EXIT_REQUESTED.store(1, Ordering::Release);
        wake_threads();
        let mut waited = 0;
        while !(&raw const LIVE).read_volatile().is_null() {
            sys::delay(EXIT_POLL_TICKS);
            waited += EXIT_POLL_TICKS;
            if waited == EXIT_REPORT_TICKS {
                report_waiting_threads();
            }
        }
    }
}

pub fn available_parallelism() -> io::Result<NonZero<usize>> {
    Ok(NonZero::<usize>::MIN)
}

pub fn current_os_id() -> Option<u64> {
    // SAFETY: FindTask(NULL) has no preconditions.
    Some(u64::from(unsafe { sys::find_task(0) }))
}

pub fn yield_now() {
    // SAFETY: setting this task's current priority makes exec reschedule.
    unsafe {
        let task = sys::find_task(0);
        let priority = with_exposed_provenance::<i8>(task as usize + LN_PRI).read();
        sys::set_task_pri(task, i32::from(priority) as u32);
    }
}

/// Thread names are given to AmigaDOS when the process is created.
pub fn set_name(_name: &CStr) {}

pub fn sleep(duration: Duration) {
    if !is_dos_process() {
        crate::sys::time::sleep_without_dos(duration);
        return;
    }
    // Round up because `sleep` must not return early.
    let mut ticks = duration.as_nanos().div_ceil(NANOS_PER_TICK);
    while ticks > 0 {
        check_exit();
        let step = ticks.min(SLEEP_SLICE_TICKS);
        // SAFETY: Delay accepts any positive tick count.
        unsafe { sys::delay(step as u32) };
        ticks -= step;
    }
}
