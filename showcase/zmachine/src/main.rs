//! A Z-machine interpreter: plays Infocom's text adventures, and the many
//! written since in the same format, from the AmigaOS shell.

// Version 6 needs a screen of the program's own, which only AmigaOS has.
#[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
mod blorb;
mod console;
#[cfg(target_os = "amigaos")]
mod display;
mod machine;
mod objects;
mod save;
mod screen;
mod text;
#[cfg_attr(not(target_os = "amigaos"), allow(dead_code))]
mod v6;

use machine::{Halt, Machine};
use screen::{Io, Screen};
use std::io::IsTerminal;
use std::process::ExitCode;

const USAGE: &str = "Usage: zmachine [--seed NUMBER] [--screen 40|80] STORY

Plays a Z-machine story file of version 3, 4, 5, 6 or 8.
--seed makes the story's random numbers repeatable.
--screen plays on a screen of its own, 40 or 80 columns wide: 320 or 640
by 200 pixels for version 6, whose pictures come from the Blorb file of
the story's name ending .blb.";

fn main() -> ExitCode {
    let mut story = None;
    let mut seed = None;
    let mut columns = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--seed" {
            seed = arguments.next().and_then(|number| number.parse().ok());
            if seed.is_none() {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        } else if argument == "--screen" {
            columns = arguments
                .next()
                .and_then(|number| number.parse::<usize>().ok())
                .filter(|number| matches!(number, 40 | 80));
            if columns.is_none() {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        } else if story.is_none() && !argument.starts_with("--") {
            story = Some(argument);
        } else {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    let Some(story) = story else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };

    let bytes = match std::fs::read(&story) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("zmachine: cannot read {story}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = machine::check(&bytes) {
        eprintln!("zmachine: {story}: {error}");
        return ExitCode::FAILURE;
    }
    // Saved games default to the story's name with a different extension.
    let save_name = std::path::Path::new(&story)
        .with_extension("sav")
        .to_string_lossy()
        .into_owned();
    let version = bytes[0];
    if version == 6 && columns.is_none() {
        eprintln!("zmachine: {story}: a version 6 story needs --screen 40 or 80");
        return ExitCode::FAILURE;
    }
    // Version 6's pictures, if they are there.
    #[cfg(target_os = "amigaos")]
    let pictures = match std::fs::read(std::path::Path::new(&story).with_extension("blb")) {
        Ok(data) if version == 6 => match blorb::Blorb::parse(data) {
            Ok(pictures) => Some(pictures),
            Err(error) => {
                eprintln!("zmachine: {story}: pictures: {error}");
                return ExitCode::FAILURE;
            }
        },
        _ => None,
    };
    #[cfg(target_os = "amigaos")]
    let kind = v6::Story::of(&bytes);
    // Colours from version 5, the first that can ask for them.
    #[cfg(target_os = "amigaos")]
    let colours = version >= 5;
    let play = |screen: Box<dyn Io + '_>| {
        let mut machine = Machine::new(bytes, save_name, seed, screen);
        match machine.run() {
            Halt::Quit => ExitCode::SUCCESS,
            Halt::Fault(message) => {
                eprintln!("\nzmachine: the story stopped: {message}");
                ExitCode::FAILURE
            }
        }
    };

    let (input, output) = (
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    );
    match columns {
        None if input && output => play(Box::new(Screen::new(
            Some(Box::new(console::Console::new())),
            true,
            false,
        ))),
        // Input or output redirected: a plain transcript.
        None => play(Box::new(Screen::new(None, false, true))),
        // Version 6 on a screen of its own, keys and the mouse from its window.
        #[cfg(target_os = "amigaos")]
        Some(columns) if version == 6 => display::run(columns, true, true, |display| {
            let Some(font) = display.font() else {
                eprintln!("zmachine: not enough chip memory");
                return ExitCode::FAILURE;
            };
            play(Box::new(v6::V6::new(
                Box::new(display),
                columns * 8,
                200,
                columns / 40,
                font,
                pictures,
                kind,
            )))
        })
        .unwrap_or_else(|error| {
            eprintln!("zmachine: {error}");
            ExitCode::FAILURE
        }),
        // On a screen of its own, with keys from its window unless input is
        // redirected, and a transcript if output is.
        #[cfg(target_os = "amigaos")]
        Some(columns) => display::run(columns, colours, false, |display| {
            play(Box::new(Screen::new(
                Some(Box::new(display)),
                input,
                !output,
            )))
        })
        .unwrap_or_else(|error| {
            eprintln!("zmachine: {error}");
            ExitCode::FAILURE
        }),
        #[cfg(not(target_os = "amigaos"))]
        Some(_) => {
            eprintln!("zmachine: --screen needs AmigaOS");
            ExitCode::FAILURE
        }
    }
}
