//! Filer: a two-pane directory utility for AmigaOS, with a batch mode for
//! the shell. It talks to the system only through the `amiga-sys` crate.
//!
//! `text`, `entry` and `layout` are plain Rust and are unit-tested on the
//! development machine; the other modules need AmigaOS.

// Only for `set_break_exit`: the program waits for Ctrl-C itself.
#![cfg_attr(target_os = "amigaos", feature(amigaos_ext))]
#![cfg_attr(not(target_os = "amigaos"), allow(dead_code))]

mod entry;
mod layout;
mod text;

#[cfg(target_os = "amigaos")]
mod cli;
#[cfg(target_os = "amigaos")]
mod engine;
#[cfg(target_os = "amigaos")]
mod gt;
#[cfg(target_os = "amigaos")]
mod gui;
#[cfg(target_os = "amigaos")]
mod selftest;
#[cfg(target_os = "amigaos")]
mod sys;

#[cfg(not(target_os = "amigaos"))]
fn main() {
    eprintln!("filer runs on AmigaOS. On this machine `cargo test` runs the unit tests of its plain modules.");
}

#[cfg(target_os = "amigaos")]
fn main() -> std::process::ExitCode {
    use amiga_sys::types as t;
    // Ctrl-C must not end the program behind its back: windows, locks and
    // notification requests are released by the code that made them.
    std::os::amigaos::process::set_break_exit(false);
    let libs = match sys::Libs::open() {
        Ok(libs) => libs,
        Err(error) => {
            eprintln!("filer: {error}. AmigaOS 2.04 or later is needed.");
            return (t::RETURN_FAIL as u8).into();
        }
    };
    let arguments: Vec<String> = std::env::args().collect();
    let window = |settings: gui::Settings| match gui::with_gui(&libs, &settings, None, |stage| stage.session(|gui| gui.run())).and_then(|ended| ended) {
        Ok(()) => t::RETURN_OK as u8,
        Err(error) => {
            // From Workbench there is no shell to print to.
            gt::request(&libs.intuition, None, c"Filer", &format!("Filer cannot start:\n{error}"), c"OK", None);
            t::RETURN_FAIL as u8
        }
    };
    let code = if sys::from_workbench(&libs.dos) {
        // The first argument is the program itself; icons selected with it
        // are the directories to show.
        let mut settings = arguments.first().map_or_else(gui::Settings::default, |program| gui::settings_from_icon(&libs, program));
        for (dir, argument) in settings.dirs.iter_mut().zip(arguments.iter().skip(1)) {
            dir.clone_from(argument);
        }
        window(settings)
    } else {
        match arguments.get(1).map(|argument| argument.to_ascii_uppercase()).as_deref() {
            None => window(gui::Settings::default()),
            Some("--SELFTEST") => selftest::run(&libs),
            Some(command @ ("COPY" | "LIST" | "DELETE")) => cli::run(&libs, command),
            Some(_) => {
                println!("{}", cli::USAGE);
                t::RETURN_WARN as u8
            }
        }
    };
    code.into()
}
