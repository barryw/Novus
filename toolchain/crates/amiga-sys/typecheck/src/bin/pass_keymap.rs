//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Input, Keymap, Layers, Timer, Utility};
use core::ptr::NonNull;

use amiga_sys::keymap::{KeyMap, MapError};

fn keys(keymap: &Keymap, event: &t::InputEvent) -> Result<usize, MapError> {
    let mut typed = [0u8; 16];
    let mut pairs = [0u8; 6];
    let default: Option<KeyMap<'_>> = keymap.AskKeyMapDefault();
    let count: usize = keymap.MapRawKey(event, &mut typed, None)?;
    if let Some(map) = &default {
        let _: usize = keymap.MapRawKey(event, &mut typed, map)?;
        let _: usize = keymap.MapANSI(&typed[..count], &mut pairs, map)?;
        let _: NonNull<t::KeyMap> = map.as_raw();
    }
    keymap.MapANSI(b"a", &mut pairs, None)
}

fn main() {
    let _ = keys as fn(_, _) -> _;
}
