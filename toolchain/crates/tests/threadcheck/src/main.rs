//! Exercises `std::thread`, synchronization, and thread failure handling on AmigaOS.
//! Usage: threadcheck <result-file>
//! The program reruns itself as `threadcheck child <mode>` to test ways of ending.

#![feature(asm_experimental_arch)]

use amiga::sys::{self, dos, types as t};
use std::arch::asm;
use std::cell::Cell;
use std::ffi::CString;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Barrier, Condvar, Mutex, OnceLock, RwLock};
use std::time::Duration;
use std::{env, fs, process, thread};

const CHILD_OUTPUT: &str = "RAM:thread-child.txt";
const FAILURE_CODE: i32 = 20;
const THREAD_EXIT_CODE: i32 = 9;

type Check = Result<(), String>;

macro_rules! ensure {
    ($condition:expr) => {
        if !$condition {
            return Err(format!("line {}: {}", line!(), stringify!($condition)));
        }
    };
}

fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

fn joined<T>(handle: thread::JoinHandle<T>) -> Result<T, String> {
    handle.join().map_err(|_| String::from("thread panicked"))
}

fn spawn_and_join() -> Check {
    let handle = thread::Builder::new().spawn(|| 40 + 2).map_err(text)?;
    ensure!(joined(handle)? == 42);
    Ok(())
}

fn named_thread() -> Check {
    let handle = thread::Builder::new()
        .name(String::from("named"))
        .stack_size(16 * 1024)
        .spawn(|| thread::current().name().map(String::from))
        .map_err(text)?;
    ensure!(handle.thread().name() == Some("named"));
    ensure!(joined(handle)?.as_deref() == Some("named"));
    ensure!(thread::current().name() == Some("main"));
    Ok(())
}

fn mutex_contention() -> Check {
    let counter = Arc::new(Mutex::new(0u32));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                for _ in 0..100 {
                    let mut value = counter.lock().unwrap();
                    let seen = *value;
                    thread::yield_now();
                    *value = seen + 1;
                }
            })
        })
        .collect();
    for handle in handles {
        joined(handle)?;
    }
    ensure!(*counter.lock().map_err(text)? == 400);
    Ok(())
}

fn condvar_handoff() -> Check {
    let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
    let other = Arc::clone(&pair);
    let handle = thread::spawn(move || {
        let (lock, ready) = &*other;
        for expected in (1..20).step_by(2) {
            let mut value = ready.wait_while(lock.lock().unwrap(), |value| *value != expected).unwrap();
            *value += 1;
            ready.notify_all();
        }
    });
    let (lock, ready) = &*pair;
    for expected in (0..20).step_by(2) {
        let mut value = ready.wait_while(lock.lock().map_err(text)?, |value| *value != expected).map_err(text)?;
        *value += 1;
        ready.notify_all();
    }
    joined(handle)?;
    let (guard, timeout) =
        ready.wait_timeout(lock.lock().map_err(text)?, Duration::from_millis(60)).map_err(text)?;
    ensure!(*guard == 20 && timeout.timed_out());
    Ok(())
}

fn channels() -> Check {
    let (sender, receiver) = mpsc::channel();
    let handles: Vec<_> = (0..3u32)
        .map(|producer| {
            let sender = sender.clone();
            thread::spawn(move || {
                for value in 0..25 {
                    sender.send(producer * 100 + value).unwrap();
                }
            })
        })
        .collect();
    drop(sender);
    let mut received: Vec<u32> = receiver.iter().collect();
    for handle in handles {
        joined(handle)?;
    }
    received.sort();
    let expected: Vec<u32> = (0..3).flat_map(|producer| (0..25).map(move |v| producer * 100 + v)).collect();
    ensure!(received == expected);

    let (_keep, empty) = mpsc::channel::<u32>();
    ensure!(empty.recv_timeout(Duration::from_millis(40)).is_err());
    Ok(())
}

fn rwlock_and_once() -> Check {
    static ONCE: OnceLock<u32> = OnceLock::new();
    static INITIALIZED: AtomicU32 = AtomicU32::new(0);
    let lock = Arc::new(RwLock::new(5u32));
    let barrier = Arc::new(Barrier::new(4));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let (lock, barrier) = (Arc::clone(&lock), Arc::clone(&barrier));
            thread::spawn(move || {
                barrier.wait();
                let value = *ONCE.get_or_init(|| {
                    INITIALIZED.fetch_add(1, Ordering::SeqCst);
                    11
                });
                let read = *lock.read().unwrap();
                *lock.write().unwrap() += 1;
                value + read.min(5)
            })
        })
        .collect();
    for handle in handles {
        ensure!(joined(handle)? == 16);
    }
    ensure!(INITIALIZED.load(Ordering::SeqCst) == 1);
    ensure!(*lock.read().map_err(text)? == 9);
    Ok(())
}

static DROPPED: AtomicU32 = AtomicU32::new(0);

struct CountsDrop;

impl Drop for CountsDrop {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

thread_local! {
    static VALUE: Cell<u32> = const { Cell::new(1) };
    static COUNTED: CountsDrop = const { CountsDrop };
}

fn thread_locals() -> Check {
    VALUE.set(7);
    let before = DROPPED.load(Ordering::SeqCst);
    let handle = thread::spawn(|| {
        let initial = VALUE.get();
        VALUE.set(9);
        COUNTED.with(|_| ());
        (initial, VALUE.get())
    });
    ensure!(joined(handle)? == (1, 9));
    ensure!(VALUE.get() == 7);
    ensure!(DROPPED.load(Ordering::SeqCst) == before + 1);
    Ok(())
}

fn scoped_threads() -> Check {
    let mut values = [1u32, 2, 3, 4];
    thread::scope(|scope| {
        for value in &mut values {
            scope.spawn(move || *value *= 10);
        }
    });
    ensure!(values == [10, 20, 30, 40]);
    Ok(())
}

fn parking() -> Check {
    let parked = thread::current();
    let handle = thread::spawn(move || parked.unpark());
    thread::park();
    joined(handle)?;
    thread::park_timeout(Duration::from_millis(40));
    Ok(())
}

fn files_from_threads() -> Check {
    let handles: Vec<_> = (0..3)
        .map(|index| {
            thread::spawn(move || -> Result<bool, String> {
                let path = format!("RAM:thread-file-{index}.txt");
                let contents = format!("thread {index}");
                fs::write(&path, &contents).map_err(text)?;
                let read = fs::read_to_string(&path).map_err(text)?;
                fs::remove_file(&path).map_err(text)?;
                Ok(read == contents)
            })
        })
        .collect();
    for handle in handles {
        ensure!(joined(handle)??);
    }
    Ok(())
}

fn stdio_locks() -> Check {
    for _ in 0..2 {
        joined(thread::spawn(|| {
            let _lock = std::io::stderr().lock();
        }))?;
        joined(thread::spawn(|| {
            let _lock = std::io::stdin().lock();
        }))?;
        joined(thread::spawn(|| {
            let _lock = std::io::stdout().lock();
        }))?;
    }
    Ok(())
}

fn libraries_from_threads() -> Check {
    let handles: Vec<_> = (0..3)
        .map(|_| {
            thread::spawn(|| -> Result<(), String> {
                for _ in 0..20 {
                    let exec = amiga::prelude::Exec::attach().map_err(text)?;
                    let _intuition = amiga::prelude::Intuition::open(&exec).map_err(text)?;
                    thread::yield_now();
                }
                Ok(())
            })
        })
        .collect();
    for handle in handles {
        joined(handle)??;
    }
    Ok(())
}

fn run_child(mode: &str) -> Result<(i32, String), String> {
    let program = env::args().next().ok_or("no program name")?;
    let command = CString::new(format!("{program} child {mode}")).map_err(text)?;
    let output_name = CString::new(CHILD_OUTPUT).map_err(text)?;
    let exec_base = sys::exec_base();
    // SAFETY: names are NUL-terminated, tags are terminated, and handles close once.
    let code = unsafe {
        let library = sys::OpenLibrary(exec_base, dos::NAME.as_ptr().cast(), 37);
        if library.is_null() {
            return Err(String::from("cannot open dos.library"));
        }
        let dos_base = library as dos::Base;
        let output = sys::Open(dos_base, output_name.as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        if output.is_null() {
            sys::CloseLibrary(exec_base, library);
            return Err(String::from("cannot open child output"));
        }
        let tags = [
            t::TagItem { ti_Tag: t::SYS_Output, ti_Data: output.0 as u32 },
            t::TagItem { ti_Tag: t::SYS_Error, ti_Data: output.0 as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        let code = sys::SystemTagList(dos_base, command.as_ptr().cast(), tags.as_ptr());
        sys::Close(dos_base, output);
        sys::CloseLibrary(exec_base, library);
        code
    };
    let output = fs::read_to_string(CHILD_OUTPUT).map_err(text)?;
    let _ = fs::remove_file(CHILD_OUTPUT);
    Ok((code, output))
}

fn check_child(mode: &str, code: i32, expected: &[&str]) -> Check {
    let (actual, output) = run_child(mode)?;
    if actual != code {
        return Err(format!("{mode} exit code {actual}: {output:?}"));
    }
    match expected.iter().find(|text| !output.contains(**text)) {
        Some(missing) => Err(format!("{mode} output lacks {missing:?}: {output:?}")),
        None => Ok(()),
    }
}

fn program_endings() -> Check {
    check_child("detached", 0, &[])?;
    check_child("stubborn", 0, &["Waiting for thread", "stubborn"])?;
    check_child("exit", THREAD_EXIT_CODE, &[])?;
    check_child("panic", FAILURE_CODE, &["thread 'worker'", "deliberate thread panic"])?;
    check_child("crash", FAILURE_CODE, &["illegal instruction", "Thread: crasher", "hunk 0+$"])?;
    check_child("main-crash", FAILURE_CODE, &["illegal instruction", "Thread: main"])
}

#[inline(never)]
fn illegal_instruction() {
    // SAFETY: the instruction traps, and the test expects the program to end here.
    unsafe { asm!(".short 0x4afc") };
}

fn named(name: &str, body: impl FnOnce() + Send + 'static) -> thread::JoinHandle<()> {
    thread::Builder::new().name(String::from(name)).spawn(body).expect("cannot spawn")
}

fn child(mode: &str) {
    match mode {
        "detached" => drop(named("sleeper", || loop {
            thread::park();
        })),
        "stubborn" => drop(named("stubborn", || {
            let exec_base = sys::exec_base();
            // SAFETY: the library stays open across Delay and is closed once.
            unsafe {
                let library = sys::OpenLibrary(exec_base, dos::NAME.as_ptr().cast(), 37);
                sys::Delay(library as dos::Base, 200);
                sys::CloseLibrary(exec_base, library);
            }
        })),
        "exit" => {
            let _worker = named("worker", || process::exit(THREAD_EXIT_CODE));
            loop {
                thread::park();
            }
        }
        "panic" => {
            let _ = named("worker", || panic!("deliberate thread panic")).join();
        }
        "crash" => {
            let _ = named("crasher", illegal_instruction).join();
        }
        "main-crash" => {
            drop(named("sleeper", || loop {
                thread::park();
            }));
            thread::sleep(Duration::from_millis(100));
            illegal_instruction();
        }
        other => {
            eprintln!("unknown mode {other:?}");
            process::exit(5);
        }
    }
    // Give detached threads time to start, so exit has something to stop.
    thread::sleep(Duration::from_millis(100));
}

fn main() {
    let arguments: Vec<String> = env::args().collect();
    if let [_, command, mode] = arguments.as_slice()
        && command == "child"
    {
        child(mode);
        return;
    }
    let [_, result_file] = arguments.as_slice() else {
        eprintln!("usage: threadcheck <result-file>");
        process::exit(5);
    };

    let checks: [(&str, fn() -> Check); 13] = [
        ("spawn", spawn_and_join),
        ("named", named_thread),
        ("mutex", mutex_contention),
        ("condvar", condvar_handoff),
        ("channels", channels),
        ("rwlock/once", rwlock_and_once),
        ("thread locals", thread_locals),
        ("scoped", scoped_threads),
        ("parking", parking),
        ("files", files_from_threads),
        ("stdio locks", stdio_locks),
        ("libraries", libraries_from_threads),
        ("endings", program_endings),
    ];
    let mut failure = None;
    for (name, check) in checks {
        println!("checking {name}");
        if let Err(error) = check() {
            failure = Some(format!("{name}: {error}"));
            break;
        }
    }
    let line = match failure {
        Some(reason) => format!("FAIL {reason}\n"),
        None => format!("PASS {} thread checks\n", checks.len()),
    };
    print!("{line}");
    let _ = fs::write(result_file, line);
}
