//! hotkeys: a Commodities Exchange program for AmigaOS that binds hotkeys
//! to shell commands, typed text, windows and screens to bring forward,
//! and ARexx commands; with a settings window and an ARexx port, `HOTKEYS`.
#![cfg_attr(not(target_os = "amigaos"), allow(dead_code))]

mod command;
mod config;
mod keys;
mod layout;

#[cfg(target_os = "amigaos")]
mod app;
#[cfg(target_os = "amigaos")]
mod gadgets;
#[cfg(target_os = "amigaos")]
mod options;
#[cfg(target_os = "amigaos")]
mod os;
#[cfg(target_os = "amigaos")]
mod selftest;
#[cfg(target_os = "amigaos")]
mod strings;

use std::process::ExitCode;

#[cfg(not(target_os = "amigaos"))]
fn main() -> ExitCode {
    eprintln!("hotkeys runs on AmigaOS; on this machine `cargo test` checks its parsers.");
    ExitCode::FAILURE
}

/// AmigaDOS return codes.
#[cfg(target_os = "amigaos")]
const WARN: u8 = 5;
#[cfg(target_os = "amigaos")]
const FAIL: u8 = 20;

#[cfg(target_os = "amigaos")]
fn main() -> ExitCode {
    use app::{App, Libs, StartError};
    use options::Options;
    use strings::{Msg, Strings};

    let libs = match Libs::open() {
        Ok(libs) => libs,
        Err(error) => {
            eprintln!("hotkeys: {error}");
            return ExitCode::from(FAIL);
        }
    };
    let mut arguments = std::env::args();
    let program = arguments.next().unwrap_or_default();
    let mut selftest = arguments.any(|argument| argument == "--selftest");

    // The tool types of the program's icon are the settings, from Workbench
    // and from the shell alike; shell arguments then replace them.
    let mut options = Options::default();
    if let Some(icon) = &libs.icon {
        let name = libs.dos.FilePart(&config::c_string(&program)).to_string_lossy().into_owned();
        if let Some(object) = icon.GetDiskObject(config::c_string(&format!("PROGDIR:{name}")).as_c_str()) {
            options.apply_icon(icon, &object);
        }
    }
    if !selftest && !os::started_from_workbench(&libs.exec) {
        match os::shell_args(&libs.dos) {
            Ok(arguments) => {
                selftest = arguments.selftest;
                options.apply_shell(arguments);
            }
            Err(error) => {
                // DOS has the words for its own error codes.
                if error.code <= 0 || !libs.dos.PrintFault(error.code, c"hotkeys") {
                    eprintln!("hotkeys: {error}");
                }
                eprintln!("Usage: hotkeys {}", os::TEMPLATE.to_string_lossy());
                return ExitCode::from(FAIL);
            }
        }
    }

    let strings = Strings::open(libs.locale.as_ref());
    if selftest {
        return selftest::run(&libs, &strings, &options);
    }
    match App::start(&libs, &strings, options) {
        Ok(mut app) => {
            app.run();
            ExitCode::SUCCESS
        }
        Err(StartError::Running) => {
            println!("{}", strings.text(Msg::AlreadyRunning));
            ExitCode::from(WARN)
        }
        Err(error) => {
            eprintln!("hotkeys: {error}");
            ExitCode::from(FAIL)
        }
    }
}
