//! layers.library: a `Layer_Info` is disposed of when its guard is dropped.

use crate::Check;
use amiga_sys::types as t;
use amiga_sys::{Exec, Layers};

pub fn check() -> Check {
    let Ok(layers) = Layers::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    // SAFETY: AvailMem takes any requirements.
    let free = || exec.AvailMem(t::MEMF_ANY) as i64;

    let info = layers.NewLayerInfo().ok_or("NewLayerInfo failed")?;
    // SAFETY: the Layer_Info is valid; it is locked once and unlocked once.
    unsafe {
        layers.LockLayerInfo(info.as_raw());
        ensure!(layers.WhichLayer(info.as_raw(), 0, 0).is_none());
        layers.UnlockLayerInfo(info.as_raw());
    }
    layers.DisposeLayerInfo(info);

    // Dropping disposes: many of them cost no memory.
    let before = free();
    for _ in 0..1024 {
        ensure!(layers.NewLayerInfo().is_some());
    }
    let lost = before - free();
    ensure!(lost < 4096);

    // into_raw gives the Layer_Info up, from_raw takes it back.
    // SAFETY: the next line takes it back.
    let raw = unsafe { layers.NewLayerInfo().ok_or("NewLayerInfo failed")?.into_raw() };
    // SAFETY: into_raw gave up the Layer_Info, which has no layers.
    drop(unsafe { amiga_sys::layers::LayerInfo::from_raw(&layers, raw) });
    ensure!(before - free() < 4096);
    Ok(())
}
