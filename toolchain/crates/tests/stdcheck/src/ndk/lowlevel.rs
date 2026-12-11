//! lowlevel.library: the reviewed methods and `safe` vectors of `amiga_sys::Lowlevel`.

use amiga_sys::lowlevel::JoyPort;
use amiga_sys::types as t;
use amiga_sys::Lowlevel;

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
    Ok(())
}
