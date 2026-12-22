
# DOS and library handles

[`Library::open`] and [`Dos::open`] close owned libraries on drop.
[`Dos::startup`] borrows the DOS library already opened by process startup.
Borrowed pointers returned by `raw()` become invalid when the owning handle
closes. Use [`Dos::stdout`] or [`Dos::stderr`] for byte output with error
reporting; [`Dos::print`] is a convenience call that does not report errors.

## Example: parse Shell arguments

```rust,no_run
use amiga_core::{Dos, parse_command_line};

fn main() {
    let Some(dos) = Dos::startup() else { return; };
    for argument in parse_command_line(dos.args()) {
        dos.print(argument.as_bytes());
        dos.print(b"\n");
    }
}
```

`Dos::args()` returns raw Shell argument bytes without the command name.
`parse_command_line` handles AmigaDOS quoting and `*` escapes. Standard
programs can use `std::env::args()` instead; it also handles Workbench file
icons. `Dos::read_file` enforces a caller-supplied size limit, and
`Dos::write_file` replaces existing contents immediately. For settings that
must survive a failed write, stage data under a new name and rename it.

## Output with failure reporting

[`DosWriter`] implements `core::fmt::Write`, so integer formatting needs no
custom decimal or hex routine. `write_bytes` accepts arbitrary bytes. The
writer borrows `Dos`; a missing output handle or failed write returns
`core::fmt::Error`. Choose `stderr()` for diagnostics rather than sending
errors to the program's data stream.

```rust,no_run
use amiga_core::{Dos, RETURN_ERROR, RETURN_OK};
use core::fmt::Write;

fn status() -> i32 {
    let Some(dos) = Dos::startup() else { return RETURN_ERROR; };
    let value = 0x1234_u32;
    if writeln!(dos.stdout(), "blocks: {value}, mask: {value:08X}").is_err() {
        let _ = dos.stderr().write_bytes(b"output failed\n");
        return RETURN_ERROR;
    }
    RETURN_OK
}

fn main() { std::process::exit(status()); }
```

## Files and device names

Pass NUL-terminated `CStr` paths to [`Dos`] file methods. `read_optional_file`
returns `Ok(None)` only for a missing file, while read errors stay errors.
`write_new_file` refuses an existing name; `write_file` truncates one. A
`rename_file` call follows AmigaDOS rename rules and does not promise to
replace an existing target or make a cross-volume update atomic. A settings
store can use [`fileops`] to share logic
between host tests and AmigaDOS.

Use `Dos::replace_file_with` to publish a complete file after writing it.
The callback receives an owned stream by reference. Returning an error
discards the staged output. A successful write and close precede publication.
The sibling `name.tmp` drawer excludes a second writer using the same API.
On replacement, DOS briefly removes the old name. If rollback fails, recover
the previous contents from `name.tmp/old`.

For large files, `open_read` and `open_write_new` return owned streams.
`read_some` distinguishes EOF from a read error; `write_all` retries short
writes. Call `finish` to detect a close error before renaming a staged file.
Dropping a stream still closes it when an operation exits early. `open_write_new`
checks for an existing name before opening, but AmigaDOS has no atomic
exclusive-create mode; serialize writers to important settings paths.

```rust,no_run
use amiga_core::{Dos, FileError};

fn create_report(dos: &Dos, bytes: &[u8]) -> Result<(), FileError> {
    dos.write_new_file(c"RAM:report.txt", bytes)?;
    // Rename to an unoccupied final name after the write closes successfully.
    dos.rename_file(c"RAM:report.txt", c"RAM:report-2026.txt")
}
```

`inhibit()` returns an [`InhibitGuard`] that resumes the handler on drop.
`format_volume()` inhibits, formats, then attempts to resume; it returns a
separate `Uninhibit` error when resume fails. Both act on an existing DOS
device name ending in `:`. Verify the selected device before calling them.

`Dos::run()` runs a NUL-terminated Shell command with the process's console
streams and returns its DOS result; a negative result means launch failed.
`Dos::run_silent()` runs a NUL-terminated Shell command with input and output
on `NIL:`. It returns `None` if either stream cannot open, or `Some(return_code)`
when the command finishes. Use it from a worker for commands that can block:

```rust,no_run
use amiga_core::{Dos, RETURN_OK};

fn restart(dos: &Dos) -> bool {
    dos.run_silent(c"C:NetShutdown TIMEOUT=5", 65_536) == Some(RETURN_OK)
}
```

For variable program paths and arguments, use `Dos::run_silent_argv()` with
NUL-terminated strings. It quotes each argument for AmigaDOS Shell and rejects
characters that could trigger expansion or line control. `None` also means
invalid input or allocation failure; `Some(code)` is the command result.

Use `Dos::stop_file_handler(device, expected_handler)` to stop a registered
filesystem from a worker. Pass a device name without its trailing colon and
a qualified handler path for an exact match. A bare filename accepts that
filename in any directory. The call waits for the handler's reply. A busy
handler may refuse with its DOS error. After `HandlerStop::Accepted(task)`,
use `wait_volume_release(task, ticks)` if teardown must finish before continuing.
An idle registration stays registered.

`Dos::device_registration()` reads only the DOS device list. It compares the
registered handler path before reporting `Running` or `Stopped`, so callers
can avoid touching a different filesystem that owns the same name. `None`
means the list could not be locked; it is not proof that a device is absent.
The snapshot can become stale as soon as the list lock is released.

```rust,no_run
use amiga_core::{DeviceRegistration, Dos};

fn nfs_state(dos: &Dos) -> Option<DeviceRegistration> {
    dos.device_registration(c"NFS0", c"L:nfs-handler")
}
```

`device_task()` captures only a handler port's identity. `volume_for_task()`
checks whether a DOS volume still references that task. Neither method opens
the filesystem. A handler may exit after either snapshot; use these methods
to observe teardown, not to dereference a handler port. After requesting
shutdown, `wait_volume_release()` polls the old task's volume for a bounded
number of DOS ticks and reports timeout or list-lock failure separately.

## Cross-process settings lock

[`NamedSemaphore::try_acquire`] uses an Exec semaphore visible to C and Rust
programs using the same name. It returns `Busy` without waiting when another
task holds the lock. The guard releases its claim on drop. Its public-memory
registration and name remain until reboot so another process can find them;
all users of that name must leave the registered semaphore in place.

```rust,no_run
use amiga_core::{NamedSemaphore, SemaphoreError};

fn update_settings() -> Result<(), SemaphoreError> {
    let _lock = NamedSemaphore::try_acquire(c"Example.Settings")?;
    // Check current state and write settings while _lock is held.
    Ok(())
}
```

## Background work in a compact application

[`Worker`] runs a [`Work`] implementation in a separate AmigaDOS process with
a 64 KiB stack. Only one worker may exist per application process. Submit one
operation, include `signal_mask()` in the window's `Wait` mask, and call
`poll()` on wake. `data()` and `data_mut()` return `None` while a job is in
flight. Dropping the worker waits for that job and the child process to exit;
a worker that is forgotten is stopped the same way when the program ends. The
data moves to the worker's process, so it must be `Send + 'static`. The
callback must avoid GUI objects and should open its own DOS handle for DOS
calls.

```rust,no_run
use amiga_core::{Dos, Work, Worker};

struct Counter(u32);
impl Work for Counter {
    fn run(&mut self, amount: u32) { self.0 += amount; }
}

fn start(dos: &Dos) {
    let Ok(mut worker) = Worker::start(dos, c"Counter worker", Counter(0)) else { return; };
    worker.submit(3);
    // In the event loop: Wait(window_mask | worker.signal_mask()), then poll.
    if worker.poll() { assert_eq!(worker.data().map(|counter| counter.0), Some(3)); }
}
```

The owner must keep servicing its event loop until `poll()` completes; close
requests should wait while `busy()` is true. [`WorkerError`] distinguishes an
existing worker, port, memory, exit-handler and process creation failures. A
callback panic ends the worker, not the program: `poll()` reports the job
ended, `panicked()` is then true, and `submit` refuses further jobs. Return
expected failures through worker data; a panic is for bugs.

## One running application instance

[`InstancePorts`] claims a group of public Exec port names atomically. Pass
old application names as conflicts when replacing a legacy program. Its first
port accepts section requests; `forward_instance()` sends the same message
layout used by C Miggy Configgy launchers. Include `signal_mask()` in the
event loop's `Wait` mask, then call `drain()` to reply to every request. Dropping
the ports removes their names and replies to pending senders.

```rust,no_run
use amiga_core::{InstancePorts, RETURN_OK, forward_instance};

fn example() {
    if forward_instance(c"Example.Main", 0).is_some() { return; }
    let Ok(ports) = InstancePorts::claim([c"Example.Main", c"Example.Old"], &[]) else { return; };
    // Add ports.signal_mask() to Wait, then service it in the event loop.
    ports.drain(|section| if section == 0 { RETURN_OK } else { 10 });
}
```
