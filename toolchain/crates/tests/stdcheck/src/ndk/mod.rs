//! Checks of the `amiga-sys` reviewed methods, one module per library, run
//! on a live system by `stdcheck --novus-check ndk`. A check must need no
//! user, leave nothing open, and skip a library the system does not have.

use crate::Check;

mod chooser;
mod clicktab;
mod colorwheel;
mod datebrowser;
mod exec;
mod handles;
mod input;
mod keymap;
mod layers;
mod listbrowser;
mod radiobutton;
mod reaction;
mod timer;
mod utility;

/// Each library's module and its `check` function.
const CHECKS: &[(&str, fn() -> Check)] = &[
    ("chooser", chooser::check),
    ("clicktab", clicktab::check),
    ("colorwheel", colorwheel::check),
    ("datebrowser", datebrowser::check),
    ("exec", exec::check),
    ("handles", handles::check),
    ("input", input::check),
    ("keymap", keymap::check),
    ("layers", layers::check),
    ("listbrowser", listbrowser::check),
    ("radiobutton", radiobutton::check),
    ("reaction", reaction::check),
    ("timer", timer::check),
    ("utility", utility::check),
];

pub fn run() -> Check {
    for (library, check) in CHECKS {
        println!("ndk: {library}");
        check().map_err(|error| format!("{library}: {error}"))?;
    }
    Ok(())
}
