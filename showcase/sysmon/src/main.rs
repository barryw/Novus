//! sysmon: a system monitor for AmigaOS. Tasks, memory, libraries, devices,
//! resources, ports, semaphores, volumes and hardware, in a GadTools window
//! on the Workbench screen or as a text report.
#![cfg_attr(not(target_os = "amigaos"), allow(dead_code))]

mod fmt;
mod graph;
mod layout;
mod model;

#[cfg(target_os = "amigaos")]
mod app;
#[cfg(target_os = "amigaos")]
mod selftest;
#[cfg(target_os = "amigaos")]
mod sys;
#[cfg(target_os = "amigaos")]
mod ui;

use std::process::ExitCode;

const USAGE: &str = "Usage: sysmon [--report FILE | --selftest]

Without arguments, opens the monitor's window on the Workbench screen.
--report FILE  writes every page to FILE as text and opens no window.
--selftest     opens the window, exercises it without a user, and prints
               PASS selftest or FAIL selftest.";

#[cfg(not(target_os = "amigaos"))]
fn main() -> ExitCode {
    eprintln!("sysmon runs on AmigaOS; this build only carries its tests (cargo test).\n\n{USAGE}");
    ExitCode::FAILURE
}

/// AmigaDOS's `RETURN_FAIL`.
#[cfg(target_os = "amigaos")]
const FAIL: u8 = 20;

#[cfg(target_os = "amigaos")]
fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if !matches!(arguments.as_slice(), [] | ["--selftest"] | ["--report", _]) {
        eprintln!("{USAGE}");
        return ExitCode::from(FAIL);
    }
    let system = match sys::System::open() {
        Ok(system) => system,
        Err(error) => {
            eprintln!("sysmon: {error}. AmigaOS 2.04 or later is needed.");
            return ExitCode::from(FAIL);
        }
    };
    let result = match arguments.as_slice() {
        ["--selftest"] => {
            let result = selftest::run(&system);
            match &result {
                Ok(()) => println!("PASS selftest"),
                Err(why) => println!("FAIL selftest: {why}"),
            }
            return if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::from(FAIL) };
        }
        ["--report", file] => write_report(&system, file),
        _ => run_window(&system),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysmon: {error}");
            ExitCode::from(FAIL)
        }
    }
}

#[cfg(target_os = "amigaos")]
fn write_report(system: &sys::System, file: &str) -> Result<(), String> {
    let path = std::ffi::CString::new(fmt::to_latin1(file)).map_err(|_| "the file name holds a NUL".to_string())?;
    let written = app::write_file(system, &path, &app::report(system))?;
    println!("sysmon: wrote {written} bytes to {file}");
    Ok(())
}

#[cfg(target_os = "amigaos")]
fn run_window(system: &sys::System) -> Result<(), String> {
    let libs = ui::UiLibs::open().map_err(|error| error.to_string())?;
    let screen = libs.intuition.LockPubScreen(None).ok_or("there is no public screen to open on")?;
    let window = ui::Ui::open(system, &libs, &screen)?;
    app::App::new(system, window, libs.has_requester()).run();
    Ok(())
}
