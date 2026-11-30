#![no_std]
#![no_main]

use amiga_core::{DeviceRegistration, Dos, NamedSemaphore, SemaphoreError, Work, Worker};
use amiga_runtime as _;
use amiga_sys::{exec, exec_base};

struct Probe(u32);

impl Work for Probe {
    fn run(&mut self, operation: u32) {
        self.0 = self.0.wrapping_add(operation);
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
    amiga_runtime::init();
    let Some(dos) = Dos::startup() else { return 20; };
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
    0
}
