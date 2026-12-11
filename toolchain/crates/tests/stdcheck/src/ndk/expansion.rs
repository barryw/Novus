//! expansion.library: the list of expansion boards and the binding lock.

use amiga_sys::Expansion;
use amiga_sys::types as t;

pub fn check() -> crate::Check {
    let Ok(expansion) = Expansion::open(37) else {
        println!("ndk: expansion skipped");
        return Ok(());
    };
    // Walk every board; each is found again by its own codes.
    let mut board = None;
    let mut boards = 0;
    while let Some(found) = expansion.FindConfigDev(board, -1, -1) {
        boards += 1;
        ensure!(boards <= 256);
        let entry = found.get();
        let (maker, product) = (i32::from(entry.cd_Rom.er_Manufacturer), i32::from(entry.cd_Rom.er_Product));
        ensure!(expansion.FindConfigDev(None, maker, product).is_some());
        ensure!(expansion.FindConfigDev(None, maker, -1).is_some() && expansion.FindConfigDev(None, -1, product).is_some());
        // SAFETY: the entry is on the system's list.
        ensure!(unsafe { (*found.as_raw().as_ptr()).cd_BoardSize } == entry.cd_BoardSize);
        board = Some(found);
    }
    println!("ndk: expansion boards {boards}");
    // Codes no board has, and codes outside their 16 and 8 bits.
    ensure!(expansion.FindConfigDev(None, 0x7fff_0000, 0x7fff_0000).is_none());
    ensure!(expansion.FindConfigDev(None, i32::MIN, i32::MAX).is_none());

    // The binding lock nests in one task and is free once every guard is gone:
    // another task then gets it without waiting forever.
    let binding = || expansion.ObtainConfigBinding().ok_or("no memory to list the binding lock");
    let outer = binding()?;
    let inner = binding()?;
    expansion.ReleaseConfigBinding(inner);
    drop(outer);
    // SAFETY: the raw call below releases the lock once.
    unsafe { binding()?.into_raw() };
    // SAFETY: this task holds the lock from the guard given up above.
    unsafe { amiga_sys::expansion::ReleaseConfigBinding(expansion.as_raw()) };
    let other = std::thread::spawn(|| {
        let Ok(expansion) = Expansion::open(37) else { return false };
        expansion.ObtainConfigBinding().is_some()
    });
    ensure!(matches!(other.join(), Ok(true)));

    // A forgotten lock is released when the handle it came from is dropped:
    // a task that waits for it meanwhile gets it then, and not before.
    let second = Expansion::open(37).map_err(|error| error.to_string())?;
    std::mem::forget(second.ObtainConfigBinding().ok_or("no memory to list the binding lock")?);
    let (got, obtained) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let Ok(expansion) = Expansion::open(37) else { return };
        let held = expansion.ObtainConfigBinding();
        let _ = got.send(held.is_some());
    });
    let early = obtained.recv_timeout(std::time::Duration::from_millis(500)).is_ok();
    drop(second);
    let late = obtained.recv_timeout(std::time::Duration::from_secs(5));
    if late.is_err() && !early {
        // Still held by this task: released here, so that the waiter ends.
        // SAFETY: this task obtained the lock once for the forgotten guard.
        unsafe { amiga_sys::expansion::ReleaseConfigBinding(expansion.as_raw()) };
    }
    let _ = waiter.join();
    if early || late != Ok(true) {
        return Err(format!("binding lock: obtained by another task before the handle was dropped {early}, after {late:?}"));
    }

    // The current binding is copied out whole.
    let mut binding = t::CurrentBinding {
        cb_ConfigDev: core::ptr::null_mut(),
        cb_FileName: core::ptr::null_mut(),
        cb_ProductString: core::ptr::null_mut(),
        cb_ToolTypes: core::ptr::null_mut(),
    };
    let guard = expansion.ObtainConfigBinding().ok_or("no memory to list the binding lock")?;
    ensure!(expansion.GetCurrentBinding(&mut binding) as usize == size_of::<t::CurrentBinding>());
    drop(guard);
    Ok(())
}
