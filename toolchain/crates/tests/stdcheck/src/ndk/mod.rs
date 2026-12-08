//! Checks of the `amiga-sys` reviewed methods, one module per library, run
//! on a live system by `stdcheck --novus-check ndk`. A check must need no
//! user, leave nothing open, and skip a library the system does not have.

use crate::Check;

mod amigaguide;
mod asl;
mod battclock;
mod bullet;
mod cardres;
mod chooser;
mod clicktab;
mod colorwheel;
mod commodities;
mod datatypes;
mod datebrowser;
mod diskfont;
mod dos;
mod exec;
mod expansion;
mod gadtools;
mod graphics;
mod handles;
mod icon;
mod iffparse;
mod input;
mod intuition;
mod keymap;
mod layers;
mod listbrowser;
mod locale;
mod lowlevel;
mod mathffp;
mod mathieeedoubbas;
mod mathieeedoubtrans;
mod mathieeesingbas;
mod mathieeesingtrans;
mod mathtrans;
mod misc;
mod nonvolatile;
mod radiobutton;
mod reaction;
mod realtime;
mod rexxsyslib;
mod timer;
mod utility;
mod wb;

/// Each library's module and its `check` function.
const CHECKS: &[(&str, fn() -> Check)] = &[
    ("amigaguide", amigaguide::check),
    ("asl", asl::check),
    ("battclock", battclock::check),
    ("bullet", bullet::check),
    ("cardres", cardres::check),
    ("chooser", chooser::check),
    ("clicktab", clicktab::check),
    ("colorwheel", colorwheel::check),
    ("commodities", commodities::check),
    ("datatypes", datatypes::check),
    ("datebrowser", datebrowser::check),
    ("diskfont", diskfont::check),
    ("dos", dos::check),
    ("exec", exec::check),
    ("expansion", expansion::check),
    ("gadtools", gadtools::check),
    ("graphics", graphics::check),
    ("handles", handles::check),
    ("icon", icon::check),
    ("iffparse", iffparse::check),
    ("input", input::check),
    ("intuition", intuition::check),
    ("keymap", keymap::check),
    ("layers", layers::check),
    ("listbrowser", listbrowser::check),
    ("locale", locale::check),
    ("lowlevel", lowlevel::check),
    ("mathffp", mathffp::check),
    ("mathieeedoubbas", mathieeedoubbas::check),
    ("mathieeedoubtrans", mathieeedoubtrans::check),
    ("mathieeesingbas", mathieeesingbas::check),
    ("mathieeesingtrans", mathieeesingtrans::check),
    ("mathtrans", mathtrans::check),
    ("misc", misc::check),
    ("nonvolatile", nonvolatile::check),
    ("radiobutton", radiobutton::check),
    ("reaction", reaction::check),
    ("realtime", realtime::check),
    ("rexxsyslib", rexxsyslib::check),
    ("timer", timer::check),
    ("utility", utility::check),
    ("wb", wb::check),
];

/// While it lives, AmigaDOS fails a call that needs a volume or assign the
/// system does not have (`ENV:` on a bare boot) instead of asking a user to
/// insert it. Libraries that read preferences on their own need this.
pub struct NoRequesters(*mut core::ffi::c_void);

impl NoRequesters {
    pub fn new() -> Self {
        // SAFETY: the caller is a process, which owns its `pr_WindowPtr`.
        unsafe {
            let process = (*amiga_sys::exec_base()).ThisTask.cast::<amiga_sys::types::Process>();
            Self(std::mem::replace(&mut (*process).pr_WindowPtr, usize::MAX as *mut _))
        }
    }
}

impl Drop for NoRequesters {
    fn drop(&mut self) {
        // SAFETY: as in `new`; this restores what was there.
        unsafe { (*(*amiga_sys::exec_base()).ThisTask.cast::<amiga_sys::types::Process>()).pr_WindowPtr = self.0 };
    }
}

/// Runs the checks of the libraries named in `only`, or all of them.
pub fn run(only: &[String]) -> Check {
    if only.iter().any(|name| !CHECKS.iter().any(|(library, _)| library == name)) {
        return Err(format!("no ndk check named in {only:?}"));
    }
    // Every library runs even after one fails: a run on hardware is slow,
    // and one failure must not hide the libraries after it.
    let mut failures = Vec::new();
    for (library, check) in CHECKS.iter().filter(|(library, _)| only.is_empty() || only.iter().any(|name| name == library)) {
        println!("ndk: {library}");
        if let Err(error) = check() {
            println!("ndk: FAILED {library}: {error}");
            failures.push(format!("{library}: {error}"));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("; ").into()) }
}
