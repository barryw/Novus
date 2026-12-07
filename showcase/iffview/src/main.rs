//! iffview: shows IFF ILBM pictures, and whatever else the system has a data
//! type for, on a screen of their own, and writes what is shown back out as
//! an ILBM.

// The development machine builds only what its unit tests use.
#![cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
// Unsafe code is allowed in the three modules that wrap what the system hands out raw.
#![deny(unsafe_code)]

mod ilbm;
mod layout;
mod legible;

#[cfg(target_os = "amigaos")]
#[allow(unsafe_code)]
mod chip;
#[cfg(target_os = "amigaos")]
#[allow(unsafe_code)]
mod clip;
#[cfg(target_os = "amigaos")]
#[allow(unsafe_code)]
mod datatype;
#[cfg(target_os = "amigaos")]
mod display;
#[cfg(target_os = "amigaos")]
mod iff;
#[cfg(target_os = "amigaos")]
mod menu;
#[cfg(target_os = "amigaos")]
mod selftest;
#[cfg(target_os = "amigaos")]
mod session;
#[cfg(target_os = "amigaos")]
mod sys;

use std::process::ExitCode;

const USAGE: &str = "Usage: iffview [FILE] [--info] [--save OUT.iff]
       iffview --selftest

Shows an IFF ILBM picture, or any picture the system has a data type for,
on a screen of its own. Without FILE a file requester asks for one.
The right mouse button has the menus: open another picture, save or copy
what is shown, scroll, read about the picture. A click of the left button,
Esc or Q quits; T switches the title bar; the cursor keys scroll a picture
larger than the screen, a screenful at a time with Shift.
--info      prints what the file holds and does not show it.
--save OUT  shows the picture, writes the screen's bitmap to OUT as an
            ILBM and quits.
--selftest  tests the program on this machine.";

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    file: Option<String>,
    info: bool,
    save: Option<String>,
    selftest: bool,
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--info" => options.info = true,
            "--selftest" => options.selftest = true,
            "--save" => match arguments.next() {
                Some(name) if !name.starts_with("--") && options.save.is_none() => options.save = Some(name),
                _ => return Err("--save needs one file name".to_string()),
            },
            option if option.starts_with("--") => return Err(format!("unknown option {option}")),
            _ if options.file.is_some() => return Err("only one picture at a time".to_string()),
            _ => options.file = Some(argument),
        }
    }
    if options.selftest && (options.file.is_some() || options.info || options.save.is_some()) {
        return Err("--selftest takes nothing else".to_string());
    }
    Ok(options)
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("iffview: {why}\n{USAGE}");
            return ExitCode::from(20);
        }
    };
    run(&options)
}

#[cfg(not(target_os = "amigaos"))]
fn run(_: &Options) -> ExitCode {
    eprintln!("iffview shows pictures on AmigaOS; this build only runs its unit tests.");
    ExitCode::FAILURE
}

#[cfg(target_os = "amigaos")]
fn run(options: &Options) -> ExitCode {
    match amiga::run(options) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("iffview: {why}");
            ExitCode::from(20)
        }
    }
}

/// True when two file names are the same to a filing system, which ignores
/// case (utility.library's `Stricmp`).
#[cfg(target_os = "amigaos")]
fn same_name(sys: &sys::Sys<'_>, a: &std::ffi::CStr, b: &std::ffi::CStr) -> bool {
    sys.utility.Stricmp(a, b) == 0
}

#[cfg(target_os = "amigaos")]
mod amiga {
    use crate::session::{self, Ended, Ui};
    use crate::sys::{Libs, Sys};
    use crate::{Options, datatype, display, iff, selftest};
    use std::ffi::CString;
    use std::process::ExitCode;

    pub fn run(options: &Options) -> Result<ExitCode, String> {
        let libs = Libs::open().map_err(|error| error.to_string())?;
        let gfx39 = libs.gfx.v39();
        let sys = Sys::new(&libs, gfx39.as_ref());
        if options.selftest {
            return Ok(selftest::run(sys));
        }

        let c_string = |name: &str| CString::new(name).map_err(|_| format!("{name:?} is not a file name"));
        let path = match &options.file {
            Some(name) => c_string(name)?,
            None => match datatype::ask_file(&sys, None, false)? {
                Some(path) => path,
                None => return Ok(ExitCode::SUCCESS),
            },
        };
        let name = path.to_string_lossy();
        let save = match &options.save {
            Some(out) => {
                let out = c_string(out)?;
                if crate::same_name(&sys, &path, &out) {
                    return Err(format!("--save would overwrite {name}, the picture to show"));
                }
                Some((out, sys.iffparse.ok_or("--save needs iffparse.library")?))
            }
            None => None,
        };

        let opened = session::open(&sys, &path).map_err(|why| format!("{name}: {why}"))?;
        if options.info {
            println!("{}", session::information(&sys, &opened));
            if save.is_none() {
                return Ok(ExitCode::SUCCESS);
            }
        }

        let ended = match save {
            Some((out, iffparse)) => display::show(sys, Some(&opened.picture), false, |shown| {
                let grabbed = shown.stage.grab(&shown.view).map_err(|error| error.to_string())?;
                let body = iff::save(&sys, iffparse, &out, &grabbed).map_err(|error| format!("{}: {error}", out.to_string_lossy()))?;
                println!("{}: {} x {} pixels, {} planes, body {body} bytes", out.to_string_lossy(), grabbed.header.width, grabbed.header.height, grabbed.header.planes);
                Ok::<_, String>(Ended::Quit)
            })
            .map_err(|error| format!("{name}: {error}"))??,
            None => session::pictures(sys, opened, &mut Ui::User, session::run)?,
        };
        Ok(match ended {
            Ended::Quit => ExitCode::SUCCESS,
            Ended::Break => {
                eprintln!("***Break");
                ExitCode::from(5)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(line: &str) -> Result<Options, String> {
        parse(line.split_whitespace().map(str::to_string))
    }

    #[test]
    fn command_lines() {
        assert_eq!(options(""), Ok(Options::default()));
        assert_eq!(options("pic.iff"), Ok(Options { file: Some("pic.iff".into()), ..Options::default() }));
        assert_eq!(options("--info pic.iff --save out.iff"), Ok(Options { file: Some("pic.iff".into()), info: true, save: Some("out.iff".into()), selftest: false }));
        assert_eq!(options("--selftest"), Ok(Options { selftest: true, ..Options::default() }));
        assert!(options("--save").is_err());
        assert!(options("a --save --info").is_err());
        assert!(options("a b").is_err());
        assert!(options("--selftest a").is_err());
        assert!(options("--frobnicate").is_err());
    }
}
