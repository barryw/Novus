//! A Z-machine interpreter: plays Infocom's text adventures, and the many
//! written since in the same format, from the AmigaOS shell.

mod console;
#[cfg(target_os = "amigaos")]
mod display;
mod machine;
mod objects;
mod save;
mod screen;
mod text;

use machine::{Halt, Machine};
use screen::Screen;
use std::io::IsTerminal;
use std::process::ExitCode;

const USAGE: &str = "Usage: zmachine [--seed NUMBER] [--screen 40|80] STORY

Plays a Z-machine story file of version 3, 4, 5 or 8.
--seed makes the story's random numbers repeatable.
--screen plays on a screen of its own, 40 or 80 columns wide.";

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
    // Colours from version 5, the first that can ask for them.
    #[cfg(target_os = "amigaos")]
    let colours = bytes[0] >= 5;
    let play = |screen: Screen<'_>| {
        let mut machine = Machine::new(bytes, save_name, seed, Box::new(screen));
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
        None if input && output => play(Screen::new(
            Some(Box::new(console::Console::new())),
            true,
            false,
        )),
        // Input or output redirected: a plain transcript.
        None => play(Screen::new(None, false, true)),
        // On a screen of its own, with keys from its window unless input is
        // redirected, and a transcript if output is.
        #[cfg(target_os = "amigaos")]
        Some(columns) => display::run(columns, colours, |display| {
            play(Screen::new(Some(Box::new(display)), input, !output))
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
