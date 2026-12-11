#![no_std]
#![no_main]

extern crate alloc;

use amiga_core::{DeviceRegistration, Dos, InstancePorts, NamedSemaphore, SemaphoreError, Work, Worker, public_port_exists};
use amiga_sys::{exec, exec_base};

struct Probe(u32);

impl Work for Probe {
    fn run(&mut self, operation: u32) {
        self.0 = self.0.wrapping_add(operation);
    }
}

/// Panics on operation 99, as a job with a bug would.
struct Panicker(u32);

impl Work for Panicker {
    fn run(&mut self, operation: u32) {
        self.0 = operation;
        if operation == 99 {
            panic!("deliberate panic in a worker");
        }
    }
}

const FORGOTTEN: &core::ffi::CStr = c"Rust worker forgotten";

unsafe extern "C" {
    static __amiga_command_line: *const u8;
    static __amiga_command_length: u32;
}

/// The first word the Shell passed.
fn mode() -> &'static [u8] {
    // SAFETY: the startup code stores the Shell's line and its length once, before main.
    let line = unsafe { core::slice::from_raw_parts(__amiga_command_line, __amiga_command_length as usize) };
    let start = line.iter().position(|&byte| byte > b' ').unwrap_or(line.len());
    let end = line[start..].iter().position(|&byte| byte <= b' ').map_or(line.len(), |length| start + length);
    &line[start..end]
}

/// Tries the claim the exit modes leave, from another process: Exec lets
/// the task that holds a claim take it again, and every Shell command runs
/// in the Shell's own process.
struct ExitClaimProbe(bool);

impl Work for ExitClaimProbe {
    fn run(&mut self, _: u32) {
        self.0 = NamedSemaphore::try_acquire(c"Rust.SemaphoreExit").is_ok();
    }
}

struct SemaphoreProbe(u8);

impl Work for SemaphoreProbe {
    fn run(&mut self, _: u32) {
        self.0 = match NamedSemaphore::try_acquire(c"Rust.SemaphoreProbe") {
            Ok(_guard) => 2,
            Err(SemaphoreError::Busy) => 1,
            Err(SemaphoreError::NoMemory) => 0,
        };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // Run by `heap-check` in its own process, before any runtime::init:
    // what the heap still holds at the end is given back all the same.
    if mode() == b"heap-leak" {
        // black_box: an allocation nothing reads may be optimized away.
        core::mem::forget(core::hint::black_box(alloc::vec![1u8; 65_536]));
        return 0;
    }
    amiga_core::runtime::init();
    let Some(dos) = Dos::startup() else { return 20; };
    match mode() {
        b"heap-check" => {
            let Ok(sys_dos) = amiga_sys::Dos::open(37) else { return 20; };
            let mut name = [0u8; 256];
            let Ok(program) = sys_dos.GetProgramName(&mut name) else { return 20; };
            // SAFETY: the file is this program, as the linker wrote it.
            let Ok(segments) = (unsafe { sys_dos.LoadSeg(program) }) else { return 20; };
            let line = b"heap-leak\n";
            let free = unsafe { exec::AvailMem(exec_base(), amiga_sys::types::MEMF_ANY) };
            // SAFETY: the segments are this program, which returns to
            // RunCommand; the line ends with a newline, as RunCommand wants.
            let result = unsafe { amiga_sys::dos::RunCommand(sys_dos.as_raw(), segments.as_raw(), 65_536, line.as_ptr(), line.len() as i32) };
            let after = unsafe { exec::AvailMem(exec_base(), amiga_sys::types::MEMF_ANY) };
            drop(segments);
            if result != 0 || after + 16_384 < free {
                let _ = core::fmt::Write::write_fmt(&mut dos.stdout(), format_args!("FAIL heap kept at exit: code {result}, free {free} before, {after} after\n"));
                return 10;
            }
            dos.print(b"PASS heap given back without init\n");
            return 0;
        }
        // Ends with a job in flight in a worker that is forgotten: the
        // worker must be stopped and gone when the program has ended.
        b"forget" => {
            let Ok(mut worker) = Worker::start(&dos, FORGOTTEN, Probe(0)) else { return 20; };
            if !worker.submit(1) { return 10; }
            core::mem::forget(worker);
            return 0;
        }
        b"gone" => {
            // SAFETY: FindTask reads the task list under the system's own lock.
            let found = unsafe { exec::FindTask(exec_base(), FORGOTTEN.as_ptr().cast()) };
            if !found.is_null() {
                dos.print(b"FAIL forgotten worker still running\n");
                return 10;
            }
            dos.print(b"PASS forgotten worker stopped at exit\n");
            return 0;
        }
        // A claim that is forgotten, or held through a panic, is released
        // when the program ends.
        b"sem-forget" => {
            let Ok(guard) = NamedSemaphore::try_acquire(c"Rust.SemaphoreExit") else { return 20; };
            core::mem::forget(guard);
            return 0;
        }
        b"sem-panic" => {
            let Ok(_guard) = NamedSemaphore::try_acquire(c"Rust.SemaphoreExit") else { return 20; };
            panic!("deliberate panic holding a claim");
        }
        // Ports that are forgotten, or held through a panic, leave Exec's
        // list when the program ends.
        b"port-forget" => {
            let Ok(ports) = InstancePorts::claim([c"Rust.InstanceExit"], &[]) else { return 20; };
            core::mem::forget(ports);
            return 0;
        }
        b"port-panic" => {
            let Ok(_ports) = InstancePorts::claim([c"Rust.InstanceExit"], &[]) else { return 20; };
            panic!("deliberate panic holding public ports");
        }
        b"port-gone" => {
            if public_port_exists(c"Rust.InstanceExit") {
                dos.print(b"FAIL public port left after the program ended\n");
                return 10;
            }
            dos.print(b"PASS public port removed at exit\n");
            return 0;
        }
        b"sem-free" => {
            let Ok(mut worker) = Worker::start(&dos, c"Rust claim probe", ExitClaimProbe(false)) else { return 20; };
            if !worker.submit(1) { return 10; }
            unsafe { exec::Wait(exec_base(), worker.signal_mask()) };
            if !worker.poll() { return 10; }
            if worker.data().map(|probe| probe.0) != Some(true) {
                dos.print(b"FAIL claim still held after the program ended\n");
                return 10;
            }
            dos.print(b"PASS claim released at exit\n");
            return 0;
        }
        _ => {}
    }
    if dos.device_registration(c"RAM", c"L:nfs-handler") != Some(DeviceRegistration::Conflict)
        || dos.device_registration(c"NFS31", c"L:nfs-handler") != Some(DeviceRegistration::Absent)
        || dos.device_task(c"NFS31") != Some(None) {
        return 10;
    }
    dos.print(b"PASS DOS device registration\n");
    let Some(Some(boot_task)) = dos.device_task(c"DH0") else { return 10; };
    if dos.volume_for_task(boot_task) != Some(true)
        || dos.wait_volume_release(boot_task, 0) != Some(false) { return 10; }
    dos.print(b"PASS DOS handler volume identity\n");
    let Ok(mut worker) = Worker::start(&dos, c"Rust worker probe", Probe(5)) else { return 20; };
    if !worker.submit(7) || worker.data_mut().is_some() { return 10; }
    unsafe { exec::Wait(exec_base(), worker.signal_mask()) };
    if !worker.poll() || worker.busy() || worker.data().map(|data| data.0) != Some(12) {
        return 10;
    }
    if !worker.submit(3) { return 10; }
    // Drop must collect this in-flight job and wait for child exit.
    drop(worker);
    dos.print(b"PASS worker job and shutdown\n");
    let Ok(guard) = NamedSemaphore::try_acquire(c"Rust.SemaphoreProbe") else { return 20; };
    let Ok(mut worker) = Worker::start(&dos, c"Rust semaphore probe", SemaphoreProbe(0)) else { return 20; };
    if !worker.submit(1) { return 10; }
    unsafe { exec::Wait(exec_base(), worker.signal_mask()) };
    if !worker.poll() || worker.data().map(|data| data.0) != Some(1) { return 10; }
    drop(guard);
    if !worker.submit(2) { return 10; }
    unsafe { exec::Wait(exec_base(), worker.signal_mask()) };
    if !worker.poll() || worker.data().map(|data| data.0) != Some(2) { return 10; }
    drop(worker);
    dos.print(b"PASS named semaphore across processes\n");
    // A panic in a job ends the worker, not the program: the owner sees the
    // job end, and the worker takes no more.
    let Ok(mut worker) = Worker::start(&dos, c"Rust panic probe", Panicker(0)) else { return 20; };
    if !worker.submit(99) { return 10; }
    unsafe { exec::Wait(exec_base(), worker.signal_mask()) };
    if !worker.poll() || worker.data().map(|data| data.0) != Some(99) { return 10; }
    if !worker.panicked() || worker.submit(1) { return 10; }
    drop(worker);
    dos.print(b"PASS worker panic ends the worker\n");
    0
}
