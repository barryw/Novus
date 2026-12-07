//! workbench.library: `UpdateWorkbench`, with or without Workbench running.

use crate::Check;
use amiga_sys::dos::Access;
use amiga_sys::wb::Update;
use amiga_sys::{Dos, Workbench};

pub fn check() -> Check {
    let _quiet = super::NoRequesters::new();
    let Ok(workbench) = Workbench::open(37) else {
        println!("ndk: wb skipped");
        return Ok(());
    };
    let dos = Dos::open(37).map_err(|error| error.to_string())?;
    let ram = dos.Lock(c"RAM:", Access::Read).map_err(|error| error.to_string())?;
    // An object that does not exist, and odd names: nothing to redraw.
    workbench.UpdateWorkbench(c"novus-ndk-no-such-object", &ram, Update::Added);
    workbench.UpdateWorkbench(c"novus-ndk-no-such-object", &ram, Update::Removed);
    workbench.UpdateWorkbench(c"", &ram, Update::Added);
    workbench.UpdateWorkbench(c"a/b:c", &ram, Update::Removed);
    // The lock is still the caller's.
    dos.UnLock(ram);
    Ok(())
}
