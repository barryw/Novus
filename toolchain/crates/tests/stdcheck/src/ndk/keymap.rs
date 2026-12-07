//! keymap.library: raw keys to characters and back with the default key map.

use crate::Check;
use amiga_sys::Keymap;
use amiga_sys::keymap::MapError;
use amiga_sys::types as t;

fn event(code: u16, qualifier: u16, dead: [u8; 4]) -> t::InputEvent {
    t::InputEvent {
        ie_NextEvent: std::ptr::null_mut(),
        ie_Class: t::IECLASS_RAWKEY as u8,
        ie_SubClass: 0,
        ie_Code: code,
        ie_Qualifier: qualifier,
        ie_position: t::InputEvent__bindgen_ty_1 {
            ie_dead: t::InputEvent__bindgen_ty_1__bindgen_ty_2 { ie_prev1DownCode: dead[0], ie_prev1DownQual: dead[1], ie_prev2DownCode: dead[2], ie_prev2DownQual: dead[3] },
        },
        ie_TimeStamp: t::timeval { tv_secs: 0, tv_micro: 0 },
    }
}

pub fn check() -> Check {
    let Ok(keymap) = Keymap::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let default = keymap.AskKeyMapDefault().ok_or("no default key map")?;
    ensure!(keymap.AskKeyMapDefault().map(|map| map.as_raw()) == Some(default.as_raw()));

    // Every character: the keys MapANSI names must type it again, as the
    // Autodoc's own example checks. Printable ASCII must be typeable.
    let mut typed = [0u8; 32];
    let mut pairs = [0u8; 6];
    for character in 0..=255u8 {
        match keymap.MapANSI(&[character], &mut pairs, None) {
            Ok(count) => {
                ensure!((1..=3).contains(&count));
                let mut dead = [0u8; 4];
                // Earlier pairs are the dead keys: the last but one is "previous 1".
                if count >= 2 {
                    dead[0] = pairs[count * 2 - 4];
                    dead[1] = pairs[count * 2 - 3];
                }
                if count == 3 {
                    dead[2] = pairs[0];
                    dead[3] = pairs[1];
                }
                let key = event(pairs[count * 2 - 2] as u16, pairs[count * 2 - 1] as u16, dead);
                ensure!(keymap.MapRawKey(&key, &mut typed, None) == Ok(1) && typed[0] == character);
                ensure!(keymap.MapRawKey(&key, &mut typed, &default) == Ok(1) && typed[0] == character);
                ensure!(keymap.MapANSI(&[character], &mut pairs, &default) == Ok(count));
            }
            Err(error) => ensure!(error == MapError::NotGeneratable && !(0x20..0x7f).contains(&character)),
        }
    }
    ensure!(keymap.MapANSI(b"", &mut pairs, None) == Ok(0));
    ensure!(keymap.MapANSI(b"Amiga", &mut typed, None) == Ok(5));

    // Buffers too small are reported, not overrun.
    let mut guard = [0xa5u8; 8];
    ensure!(keymap.MapANSI(b"a", &mut guard[..1], None) == Err(MapError::Overflow));
    ensure!(keymap.MapANSI(b"Amiga", &mut guard[..4], None) == Err(MapError::Overflow));
    ensure!(guard[4..] == [0xa5; 4]);
    // F1 is a sequence of several bytes.
    let f1 = event(0x50, 0, [0; 4]);
    let length = keymap.MapRawKey(&f1, &mut typed, None).map_err(|error| error.to_string())?;
    ensure!(length > 1);
    let mut guard = [0xa5u8; 8];
    ensure!(keymap.MapRawKey(&f1, &mut guard[..1], None) == Err(MapError::Overflow));
    ensure!(keymap.MapRawKey(&f1, &mut guard[..0], None) == Err(MapError::Overflow));
    ensure!(guard[1..] == [0xa5; 7]);

    // Only raw key events are passed on.
    let mut mouse = event(0x20, 0, [0; 4]);
    mouse.ie_Class = t::IECLASS_RAWMOUSE as u8;
    ensure!(keymap.MapRawKey(&mouse, &mut typed, None) == Err(MapError::NotRawKey));

    // Any code, qualifier and dead-key history gives a count within the buffer.
    let mut seed = 0x1234_5678u32;
    for code in (0..0x200u16).chain((0x200..=0xffffu16).step_by(251)) {
        for qualifier in [0u16, 0x0001, 0x0004, 0x0008, 0x0010, 0x0200, 0x8000, 0xffff] {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            for dead in [[0u8; 4], seed.to_be_bytes()] {
                match keymap.MapRawKey(&event(code, qualifier, dead), &mut typed, None) {
                    // Codes that are no key (above 0x77 without the key-up bit) are not passed on.
                    Ok(length) => ensure!(length <= typed.len() && (code & !0x80 <= 0x77 || length == 0)),
                    Err(error) => ensure!(error == MapError::Overflow),
                }
            }
        }
    }
    Ok(())
}
