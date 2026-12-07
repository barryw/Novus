//! Fontbook: a font browser and specimen printer for AmigaOS, built with the
//! ReAction classes of AmigaOS 3.2 through `amiga-sys`.

mod fonts;
mod ilbm;

#[cfg(target_os = "amigaos")]
mod boopsi;
#[cfg(target_os = "amigaos")]
mod gui;
#[cfg(target_os = "amigaos")]
mod render;
#[cfg(target_os = "amigaos")]
mod selftest;
#[cfg(target_os = "amigaos")]
mod sys;

use std::process::ExitCode;

const USAGE: &str = "Usage: fontbook                              open the window (AmigaOS 3.2)
       fontbook LIST                         print the font catalogue
       fontbook SPECIMEN <font> <size> <to>  write a specimen as an IFF ILBM picture
       fontbook --selftest                   test the program on this system";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Window,
    List,
    Specimen { font: String, size: u16, to: String },
    SelfTest,
}

impl Command {
    /// Reads the arguments after the program's name. Keywords are in any case, as AmigaDOS has them.
    fn parse(arguments: &[String]) -> Result<Self, String> {
        let keyword = arguments.first().map(|word| word.to_ascii_uppercase());
        match (keyword.as_deref(), &arguments[arguments.len().min(1)..]) {
            (None, _) => Ok(Self::Window),
            (Some("LIST"), []) => Ok(Self::List),
            (Some("--SELFTEST"), []) => Ok(Self::SelfTest),
            (Some("SPECIMEN"), [font, size, to]) => match size.parse() {
                Ok(size @ 4..=200) => Ok(Self::Specimen { font: font.clone(), size, to: to.clone() }),
                _ => Err(format!("the size must be a number from 4 to 200, not {size}")),
            },
            _ => Err(USAGE.into()),
        }
    }
}

#[cfg(not(target_os = "amigaos"))]
fn run(_: Command) -> Result<(), String> {
    Err("fontbook runs on AmigaOS".into())
}

#[cfg(target_os = "amigaos")]
fn run(command: Command) -> Result<(), String> {
    let libs = sys::Libs::open().map_err(|error| format!("{error}: Kickstart 2.04 or later is needed"))?;
    if command != Command::Window {
        // From the shell a volume that is not there is an error, not a requester to wait at.
        return sys::without_requesters(&libs, || command_line(&libs, command));
    }
    match gui::with_gui(&libs, &fonts::families(&sys::enumerate(&libs)?), |gui| gui.open().and_then(|()| gui.run())) {
        Ok(result) => result,
        Err(gui::Unavailable::Classes(error)) => Err(format!("the window needs the ReAction classes of AmigaOS 3.2 ({error}); LIST and SPECIMEN work without them")),
        Err(gui::Unavailable::Failed(fault)) => Err(fault),
    }
}

#[cfg(target_os = "amigaos")]
fn command_line(libs: &sys::Libs, command: Command) -> Result<(), String> {
    use render::{Look, View};
    if command == Command::SelfTest {
        return selftest::run(libs);
    }
    let families = fonts::families(&sys::enumerate(libs)?);
    match command {
        Command::List => render::write_catalogue(libs, &families, None),
        Command::Specimen { font, size, to } => {
            let wanted = font.to_ascii_lowercase();
            let wanted = wanted.strip_suffix(".font").unwrap_or(&wanted);
            let family = families.iter().find(|family| family.name.to_ascii_lowercase() == wanted).ok_or_else(|| format!("there is no font called {font}; LIST shows the fonts"))?;
            let view = View { size, ..View::new(Some(family.clone())) };
            render::export(libs, &view, &to, &Look::of_default_screen(libs))
        }
        _ => Ok(()),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match Command::parse(&arguments).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            eprintln!("fontbook: {fault}");
            ExitCode::from(10)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Command;

    #[test]
    fn commands_are_parsed() {
        let parse = |line: &str| Command::parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(parse(""), Ok(Command::Window));
        assert_eq!(parse("list"), Ok(Command::List));
        assert_eq!(parse("--selftest"), Ok(Command::SelfTest));
        assert_eq!(parse("Specimen topaz 8 RAM:t.iff"), Ok(Command::Specimen { font: "topaz".into(), size: 8, to: "RAM:t.iff".into() }));
        assert!(parse("SPECIMEN topaz 999 RAM:t").is_err());
        assert!(parse("SPECIMEN topaz").is_err());
        assert!(parse("LIST extra").is_err());
    }
}
