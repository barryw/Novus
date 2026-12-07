//! lowlevel.library: the reviewed methods and `safe` vectors of `amiga_sys::Lowlevel`.

use amiga_sys::types as t;
use amiga_sys::{Lowlevel, Tags};

pub fn check() -> crate::Check {
    let Ok(lowlevel) = Lowlevel::open(40) else {
        println!("skipped");
        return Ok(());
    };
    // A port that does not exist is never passed on.
    ensure!(lowlevel.ReadJoyPort(4) == t::JP_TYPE_NOTAVAIL && lowlevel.ReadJoyPort(u32::MAX) == t::JP_TYPE_NOTAVAIL);
    let state = lowlevel.ReadJoyPort(1);
    println!("ndk: lowlevel: port 1 state {state:#010x}");
    ensure!([t::JP_TYPE_NOTAVAIL, t::JP_TYPE_GAMECTLR, t::JP_TYPE_MOUSE, t::JP_TYPE_JOYSTK, t::JP_TYPE_UNKNOWN].contains(&(state & t::JP_TYPE_MASK)));
    // SAFETY: the base is open; lib_Revision is read, not written.
    let revision = unsafe { (*lowlevel.as_raw()).lib_Revision };
    if lowlevel.version() > 40 || revision >= 27 {
        // SAFETY: the vector exists from 40.27; the list is terminated and holds no pointers.
        ensure!(unsafe { lowlevel.SetJoyPortAttrsA(1, &Tags::new().tag(t::SJA_Reinitialize, 0u32)) });
    }

    // Nobody is at the keyboard: no qualifiers, and no key, which the Autodoc
    // gives as FF and version 40 returns as FFFF.
    let key = lowlevel.GetKey();
    println!("ndk: lowlevel: key {key:#010x}");
    ensure!(key >> 16 == 0 && key & 0xff == 0xff);
    let mut keys = [t::KeyQuery { kq_KeyCode: 0x45, kq_Pressed: 1 }; 300];
    lowlevel.QueryKeys(&mut keys);
    ensure!(keys.iter().all(|key| key.kq_KeyCode == 0x45 && key.kq_Pressed == 0));
    lowlevel.QueryKeys(&mut []);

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
