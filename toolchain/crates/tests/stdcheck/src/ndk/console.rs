//! A console in raw mode: `Library::SetMode` sets it cooked again however
//! the program that set it raw ends.

use amiga_sys::dos::{File, OpenMode};
use amiga_sys::types as t;
use amiga_sys::Dos;
use std::process::Command;
use std::time::{Duration, Instant};

/// `id_DiskType` of a console in cooked mode, 'CON\0'.
const COOKED: t::LONG = 0x434f_4e00;
/// `id_DiskType` of a console in raw mode, 'RAW\0'.
const RAW: t::LONG = 0x5241_5700;

/// The file a child writes once its console is raw.
const HELD: &str = "T:novus-console-held";

pub fn check() -> crate::Check {
    let dos = Dos::open(37).map_err(crate::text)?;
    let console = dos.Open(c"CON:0/0/320/80/novus-raw-mode", OpenMode::New).map_err(crate::text)?;
    // The handler's own report tells the two modes apart.
    ensure!(!raw(&dos, &console)?);
    let console = dos.SetMode(console).map_err(|_| "the console did not go raw")?;
    ensure!(raw(&dos, &console)?);
    let console = console.into_file();
    ensure!(!raw(&dos, &console)?);
    let console = dos.SetMode(console).map_err(|_| "the console did not go raw again")?;
    drop(console);

    // A child given a console of this program's sets it raw and ends
    // without setting it back, in each way a program can end.
    let console = dos.Open(c"CON:0/0/320/80/novus-raw-child", OpenMode::New).map_err(crate::text)?;
    let handle = console.as_raw().0.to_string();
    let program = std::env::current_exe().map_err(crate::text)?;
    let _ = std::fs::remove_file(HELD);
    for (mode, code) in [("forget", 0), ("exit", 7), ("panic", 20), ("crash", 20), ("break", 5)] {
        let mut child = Command::new(&program).args(["--novus-child-console", mode, &handle]).spawn().map_err(crate::text)?;
        if mode == "break" {
            let started = Instant::now();
            while std::fs::metadata(HELD).is_err() {
                if started.elapsed() > Duration::from_secs(20) || child.try_wait().map_err(crate::text)?.is_some() {
                    let _ = child.kill();
                    return Err("break: the child did not set the console raw".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            child.kill().map_err(crate::text)?;
        }
        let status = child.wait().map_err(crate::text)?;
        let _ = std::fs::remove_file(HELD);
        if status.code() != Some(code) {
            return Err(format!("{mode}: the child returned {:?}, not {code}", status.code()));
        }
        if raw(&dos, &console)? {
            return Err(format!("{mode}: the console is still raw after the child ended"));
        }
    }
    println!("ndk: console: a console a child forgot, exited, panicked, crashed or was broken in raw mode is cooked again");
    Ok(())
}

/// True when the console is raw, as its handler reports it to
/// `ACTION_DISK_INFO`.
fn raw(dos: &Dos, console: &File<'_>) -> Result<bool, String> {
    #[repr(C, align(4))]
    struct Info(t::InfoData);
    // SAFETY: every bit pattern is an InfoData.
    let mut info = Info(unsafe { core::mem::zeroed() });
    // SAFETY: the console is open, so its handle is a FileHandle with a
    // handler port; the packet's InfoData is longword aligned and writable.
    let done = unsafe {
        let port = (*console.as_raw().to_ptr::<t::FileHandle>()).fh_Type;
        let info = (&raw mut info.0).addr() >> 2;
        dos.DoPkt(port, t::ACTION_DISK_INFO as t::LONG, info as t::LONG, 0, 0, 0, 0)
    };
    match (done, info.0.id_DiskType) {
        (0, _) => Err(format!("the console refused ACTION_DISK_INFO: error {}", dos.IoErr())),
        (_, RAW) => Ok(true),
        (_, COOKED) => Ok(false),
        (_, other) => Err(format!("the console reports disk type {other:#x}")),
    }
}

/// The child: sets the console `handle` names raw and ends in the way
/// `mode` names without setting it back.
pub fn hold(mode: &str, handle: &str) {
    let Ok(dos) = Dos::open(37) else { std::process::exit(30) };
    let Ok(handle) = handle.parse() else { std::process::exit(31) };
    // SAFETY: the parent keeps the console open until this child has ended.
    let console = unsafe { File::borrowed(&dos, t::BPTR(handle)) };
    let Ok(raw) = dos.SetMode(console) else { std::process::exit(32) };
    match mode {
        "exit" => std::process::exit(7),
        "panic" => panic!("deliberate panic with a console raw"),
        // SAFETY: none; the CPU exception ILLEGAL takes is the point.
        "crash" => unsafe { core::arch::asm!(".short 0x4afc") },
        "break" => {
            let _ = std::fs::write(HELD, b"raw");
            // std ends the program with code 5 when a sleep sees Ctrl-C.
            loop {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        _ => {
            std::mem::forget(raw);
            std::mem::forget(dos);
        }
    }
}
