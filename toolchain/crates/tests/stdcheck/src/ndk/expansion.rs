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
    let outer = expansion.ObtainConfigBinding();
    let inner = expansion.ObtainConfigBinding();
    expansion.ReleaseConfigBinding(inner);
    drop(outer);
    expansion.ObtainConfigBinding().into_raw();
    // SAFETY: this task holds the lock from the guard given up above.
    unsafe { amiga_sys::expansion::ReleaseConfigBinding(expansion.as_raw()) };
    let other = std::thread::spawn(|| {
        let Ok(expansion) = Expansion::open(37) else { return false };
        drop(expansion.ObtainConfigBinding());
        true
    });
    ensure!(matches!(other.join(), Ok(true)));

    // The current binding is copied out whole.
    let mut binding = t::CurrentBinding {
        cb_ConfigDev: core::ptr::null_mut(),
        cb_FileName: core::ptr::null_mut(),
        cb_ProductString: core::ptr::null_mut(),
        cb_ToolTypes: core::ptr::null_mut(),
    };
    let guard = expansion.ObtainConfigBinding();
    ensure!(expansion.GetCurrentBinding(&mut binding) as usize == size_of::<t::CurrentBinding>());
    drop(guard);
    Ok(())
}
