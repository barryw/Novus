//! input.device: the qualifier snapshot.

use crate::Check;
use amiga_sys::Input;

pub fn check() -> Check {
    {
        let input = Input::open(0, 0).map_err(|error| error.to_string())?;
        let qualifier = input.PeekQualifier();
        println!("ndk: input: qualifiers {qualifier:#06x}");
        // Nobody is at the keyboard: two snapshots agree.
        ensure!(input.PeekQualifier() == qualifier);
        Ok(())
    }
}
