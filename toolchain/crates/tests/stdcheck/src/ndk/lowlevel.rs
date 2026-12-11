//! lowlevel.library: the reviewed methods and `safe` vectors of `amiga_sys::Lowlevel`.

use amiga_sys::lowlevel::JoyPort;
use amiga_sys::types as t;
use amiga_sys::Lowlevel;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub fn check() -> crate::Check {
    let Ok(lowlevel) = Lowlevel::open(40) else {
        println!("skipped");
        return Ok(());
    };
    // A port that does not exist cannot be read.
    ensure!(JoyPort::new(&lowlevel, 4).is_none() && JoyPort::new(&lowlevel, u32::MAX).is_none());
    // SAFETY: the base is open; its revision and open count are read, not written.
    let (revision, opens) = (unsafe { (*lowlevel.as_raw()).lib_Revision }, || unsafe { (*lowlevel.as_raw()).lib_OpenCnt });
    let before = opens();
    // The potgo bits nobody holds: reading port 1 claims its four.
    let potgo = amiga_sys::Potgo::open().map_err(|error| error.to_string())?;
    // SAFETY: the bits allocated are freed again at once.
    let unclaimed = || unsafe {
        let bits = potgo.AllocPotBits(0xf000);
        potgo.FreePotBits(bits);
        bits
    };
    let free = unclaimed();
    match JoyPort::new(&lowlevel, 1) {
        // Before 40.27 a port cannot be given back, so it is not claimed.
        None => ensure!(lowlevel.version() == 40 && revision < 27),
        Some(port) => {
            ensure!(port.number() == 1 && opens() == before + 1);
            let state = lowlevel.ReadJoyPort(&port);
            println!("ndk: lowlevel: port 1 state {state:#010x}");
            ensure!([t::JP_TYPE_NOTAVAIL, t::JP_TYPE_GAMECTLR, t::JP_TYPE_MOUSE, t::JP_TYPE_JOYSTK, t::JP_TYPE_UNKNOWN].contains(&(state & t::JP_TYPE_MASK)));
            let claimed = free & !unclaimed();
            println!("ndk: lowlevel: potgo bits {free:#06x} free, {claimed:#06x} claimed by the read");
            ensure!(claimed != 0 || state & t::JP_TYPE_MASK == t::JP_TYPE_NOTAVAIL || free == 0);
            // Dropping the port gives its hardware back.
            drop(port);
            ensure!(unclaimed() == free);
            // A port that was never read is dropped without a call.
            drop(JoyPort::new(&lowlevel, 2));
            // A port read and forgotten keeps its hardware and the library
            // until the handle it came from is dropped, which gives both back.
            let second = Lowlevel::open(40).map_err(|error| error.to_string())?;
            let port = JoyPort::new(&second, 1).ok_or("no port 1 from a second handle")?;
            let _ = second.ReadJoyPort(&port);
            std::mem::forget(port);
            let (held, kept) = (opens(), unclaimed());
            drop(second);
            let (after, back) = (opens(), unclaimed());
            println!("ndk: lowlevel: forgotten port: opens {held} held, {after} after; potgo bits free {kept:#06x} held, {back:#06x} after");
            if held != before + 2 || after != before || back != free {
                return Err(format!("forgotten port: opens {held} held, {after} after (from {before}); potgo bits free {kept:#06x} held, {back:#06x} after (from {free:#06x})"));
            }
        }
    }
    ensure!(opens() == before);

    // Nobody is at the keyboard: no qualifiers, and no key, which the Autodoc
    // gives as FF and version 40 returns as FFFF.
    let key = lowlevel.GetKey();
    println!("ndk: lowlevel: key {key:#010x}");
    ensure!(key >> 16 == 0 && key & 0xff == 0xff);
    let mut keys = [t::KeyQuery { kq_KeyCode: 0x45, kq_Pressed: 1 }; 300];
    lowlevel.QueryKeys(&mut keys);
    ensure!(keys.iter().all(|key| key.kq_KeyCode == 0x45 && key.kq_Pressed == 0));
    lowlevel.QueryKeys(&mut []);
    // Codes that are not rawkey codes are answered without being passed on.
    // (Version 47 reports the undefined code 0x7f as pressed when it is passed on.)
    let mut keys = [0x45u16, 0x80, 0x77, 0xffff, 0x100, 0x00, 0x01, 0x78, 0x7f].map(|code| t::KeyQuery { kq_KeyCode: code, kq_Pressed: 1 });
    lowlevel.QueryKeys(&mut keys);
    ensure!(keys.iter().all(|key| key.kq_Pressed == 0) && keys[3].kq_KeyCode == 0xffff);
    let mut keys = [t::KeyQuery { kq_KeyCode: 0x8000, kq_Pressed: 1 }; 3];
    lowlevel.QueryKeys(&mut keys);
    ensure!(keys.iter().all(|key| key.kq_Pressed == 0));

    let language = lowlevel.GetLanguageSelection();
    println!("ndk: lowlevel: language {language}");
    ensure!(u32::from(language) <= t::LANG_KOREAN);

    // The first result is meaningless; the second measures the pause.
    let mut context = t::EClockVal { ev_hi: 0, ev_lo: 0 };
    lowlevel.ElapsedTime(&mut context);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let elapsed = lowlevel.ElapsedTime(&mut context);
    println!("ndk: lowlevel: 0.5 s measured as {:.3}", f64::from(elapsed) / 65536.0);
    ensure!((0x4000..0x2_0000).contains(&elapsed));
    interrupts(&lowlevel)?;
    forgotten_interrupts(&lowlevel)
}

// Adds one to the long A1 points at: an interrupt routine as lowlevel.library
// calls it, which keeps the registers it must and returns 0 in D0. The
// assembler takes no memory operand for ADDQ: $5291 is `addq.l #1,(a1)`.
std::arch::global_asm!(".globl novus_lowlevel_count\nnovus_lowlevel_count:\n.short 0x5291\nmoveq #0,%d0\nrts");

unsafe extern "C" {
    fn novus_lowlevel_count();
}

/// What each routine counts in: a long the interrupt adds to.
static COUNTS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

fn routine() -> t::APTR {
    novus_lowlevel_count as *const () as t::APTR
}

fn count(index: usize) -> t::APTR {
    COUNTS[index].as_ptr().cast()
}

/// Whether the count at `index` goes up within half a second.
fn counting(index: usize) -> bool {
    let start = COUNTS[index].load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(500));
    COUNTS[index].load(Ordering::Relaxed) != start
}

/// Each routine runs while added, and no more once its owner is dropped.
fn interrupts(lowlevel: &Lowlevel) -> crate::Check {
    // SAFETY: the routine adds to a static long and keeps the interrupt rules.
    let vblank = unsafe { lowlevel.AddVBlankInt(routine(), count(0)) }.ok_or("the vertical blank interrupt is taken")?;
    ensure!(counting(0));
    // One vertical blank routine in the whole system.
    // SAFETY: as above.
    ensure!(unsafe { lowlevel.AddVBlankInt(routine(), count(0)) }.is_none());
    drop(vblank);
    ensure!(!counting(0));

    // SAFETY: as above.
    let timer = unsafe { lowlevel.AddTimerInt(routine(), count(1)) }.ok_or("no CIA timer free")?;
    ensure!(!counting(1));
    ensure!(!timer.start_timer(90_001, true) && timer.start_timer(10_000, true));
    ensure!(counting(1));
    timer.stop_timer();
    ensure!(!counting(1));
    ensure!(timer.start_timer(10_000, true));
    drop(timer);
    ensure!(!counting(1));

    // Nobody types: the keyboard routine is only added and removed.
    // SAFETY: as above.
    let keyboard = unsafe { lowlevel.AddKBInt(routine(), count(2)) }.ok_or("the keyboard interrupt is taken")?;
    // SAFETY: as above.
    ensure!(unsafe { lowlevel.AddKBInt(routine(), count(2)) }.is_none());
    ensure!(!keyboard.start_timer(10_000, true));
    drop(keyboard);
    println!("ndk: lowlevel: vertical blank, timer and keyboard routines added and removed");
    Ok(())
}

/// Each source is free: a routine can be added to it, and is removed again.
/// Names those that are not.
fn taken(lowlevel: &Lowlevel) -> Vec<&'static str> {
    let mut taken = Vec::new();
    // SAFETY: the routine adds to a static long and keeps the interrupt
    // rules; each is removed at once.
    unsafe {
        if lowlevel.AddKBInt(routine(), count(2)).is_none() {
            taken.push("keyboard");
        }
        if lowlevel.AddTimerInt(routine(), count(1)).is_none() {
            taken.push("timer");
        }
        if lowlevel.AddVBlankInt(routine(), count(0)).is_none() {
            taken.push("vertical blank");
        }
    }
    taken
}

/// A child that adds all three and ends without removing them, in each way a
/// program can end, leaves each source free.
fn forgotten_interrupts(lowlevel: &Lowlevel) -> crate::Check {
    let program = std::env::current_exe().map_err(crate::text)?;
    let _ = std::fs::remove_file(HELD);
    for (mode, code) in [("forget", 0), ("exit", 7), ("panic", 20), ("crash", 20), ("break", 5)] {
        let mut child = Command::new(&program).args(["--novus-child-lowlevel", mode]).spawn().map_err(crate::text)?;
        if mode == "break" {
            let started = Instant::now();
            while std::fs::metadata(HELD).is_err() {
                if started.elapsed() > Duration::from_secs(20) || child.try_wait().map_err(crate::text)?.is_some() {
                    let _ = child.kill();
                    return Err("break: the child did not take hold".into());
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
        let taken = taken(lowlevel);
        if !taken.is_empty() {
            return Err(format!("{mode}: still added after the child ended: {}", taken.join(", ")));
        }
    }
    println!("ndk: lowlevel: routines of a child that forgot, exited, panicked, crashed or was broken were removed");
    Ok(())
}

/// The file a child writes once it holds all three.
const HELD: &str = "T:novus-lowlevel-held";

/// The child: adds a routine to each source, sees two of them run, and ends
/// in the way `mode` names without removing any.
pub fn hold(mode: &str) {
    let Ok(lowlevel) = Lowlevel::open(40) else { std::process::exit(30) };
    // SAFETY: the routine adds to a static long and keeps the interrupt rules.
    let (Some(keyboard), Some(timer), Some(vblank)) = (unsafe { lowlevel.AddKBInt(routine(), count(2)) },
        unsafe { lowlevel.AddTimerInt(routine(), count(1)) }, unsafe { lowlevel.AddVBlankInt(routine(), count(0)) }) else {
        std::process::exit(31);
    };
    if !timer.start_timer(10_000, true) || !counting(0) || !counting(1) {
        std::process::exit(32);
    }
    match mode {
        "exit" => std::process::exit(7),
        "panic" => panic!("deliberate panic while holding interrupts"),
        // SAFETY: none; the CPU exception ILLEGAL takes is the point.
        "crash" => unsafe { core::arch::asm!(".short 0x4afc") },
        "break" => {
            let _ = std::fs::write(HELD, b"held");
            // std ends the program with code 5 when a sleep sees Ctrl-C.
            loop {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        _ => {
            std::mem::forget(keyboard);
            std::mem::forget(timer);
            std::mem::forget(vblank);
            std::mem::forget(lowlevel);
        }
    }
}
