//! Checks of the `amiga-sys` reviewed methods, one module per library, run
//! on a live system by `stdcheck --novus-check ndk`. A check must need no
//! user, leave nothing open, and skip a library the system does not have.

use crate::Check;

mod handles;

/// Each library's module and its `check` function.
const CHECKS: &[(&str, fn() -> Check)] = &[("handles", handles::check)];

pub fn run() -> Check {
    for (library, check) in CHECKS {
        println!("ndk: {library}");
        check().map_err(|error| format!("{library}: {error}"))?;
    }
    Ok(())
}
