//! Measure which DOS list locks conflict with a live GetDeviceProc on another task.
//! This probe neither modifies the DOS list nor stops a handler.
use amiga_core::{DeviceRegistration, Dos};
use amiga_sys::{dos, exec, types as t};
use std::ffi::{CStr, CString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

const READER: u32 = t::LDF_DEVICES | t::LDF_READ;
const WRITER: u32 = t::LDF_DEVICES | t::LDF_WRITE;

fn attempt(base: dos::Base) -> bool {
    unsafe {
        // AttemptLockDosList can also return 1 on older Kickstarts.
        let locked = dos::AttemptLockDosList(base, WRITER) as usize > 1;
        if locked {
            dos::UnLockDosList(base, WRITER);
        }
        locked
    }
}

#[derive(Clone, Copy)]
enum Hold {
    List,
    Device,
}

fn sample(owner: &Dos, path: &CStr, hold: Hold) -> Result<bool, &'static str> {
    let phase = AtomicUsize::new(0);
    let parent = unsafe { exec::FindTask(amiga_sys::exec_base(), std::ptr::null()) } as usize;
    thread::scope(|scope| {
        let holder = scope.spawn(|| {
            let Some(dos) = Dos::open(37) else { return };
            let base = dos.raw();
            if unsafe { exec::FindTask(amiga_sys::exec_base(), std::ptr::null()) } as usize
                == parent
            {
                return;
            }
            // Acquire and release on the same DOS process. Keep the handle opaque.
            unsafe {
                let handle = match hold {
                    Hold::List => dos::AttemptLockDosList(base, READER).cast::<()>(),
                    Hold::Device => {
                        dos::GetDeviceProc(base, path.as_ptr().cast(), std::ptr::null_mut()).cast()
                    }
                };
                if handle as usize <= 1 {
                    return;
                }
                phase.store(1, Ordering::Release);
                // End the hold independently even if this OS waits inside an attempt.
                for _ in 0..25 {
                    if phase.load(Ordering::Acquire) != 1 {
                        break;
                    }
                    dos::Delay(base, 1);
                }
                let _ = phase.compare_exchange(1, 3, Ordering::AcqRel, Ordering::Acquire);
                match hold {
                    Hold::List => dos::UnLockDosList(base, READER),
                    Hold::Device => dos::FreeDeviceProc(base, handle.cast()),
                }
            }
        });
        while phase.load(Ordering::Acquire) == 0 {
            if holder.is_finished() {
                return Err("independent holder unavailable");
            }
            owner.delay(1);
        }
        let got = attempt(owner.raw());
        let held = phase
            .compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        holder.join().map_err(|_| "second task panicked")?;
        if !held {
            return Err("holder expired before writer finished");
        }
        Ok(got)
    })
}

fn idle() -> Result<(), &'static str> {
    thread::spawn(|| {
        let dos = Dos::open(37).ok_or("worker DOS unavailable")?;
        attempt(dos.raw()).then_some(()).ok_or("idle writer busy")
    })
    .join()
    .map_err(|_| "worker panicked")?
}

fn run(device: &str) -> Result<(), &'static str> {
    let dos = Dos::open(37).ok_or("dos.library unavailable")?;
    if device != "RAM:" {
        let name = device.strip_suffix(':').ok_or("expected DEVICE:")?;
        let name = CString::new(name).map_err(|_| "invalid name")?;
        if dos.device_registration(&name, c"L:nfs-handler") != Some(DeviceRegistration::Running) {
            return Err("expected an already running NFS device");
        }
    }
    let path = CString::new(device).map_err(|_| "invalid name")?;
    idle()?;
    if sample(&dos, &path, Hold::List)? {
        return Err("writer acquired while another task held list read lock");
    }
    if !sample(&dos, &path, Hold::Device)? {
        return Err("writer refused while another task held DevProc");
    }
    idle()?;
    println!("{device} PASS reader excluded writer, DevProc allowed writer, idle OK");
    Ok(())
}

fn main() {
    if let Err(e) = run(&std::env::args().nth(1).unwrap_or_else(|| "RAM:".into())) {
        eprintln!("FAIL: {e}");
        std::process::exit(20);
    }
}
