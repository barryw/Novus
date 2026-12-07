//! A Z-machine interpreter: plays Infocom's text adventures, and the many
//! written since in the same format, from the AmigaOS shell.

#![cfg_attr(target_os = "amigaos", feature(asm_experimental_arch))]

mod console;
mod machine;
mod objects;
mod save;
mod screen;
mod text;

use machine::{Halt, Machine};
use std::process::ExitCode;

const USAGE: &str = "Usage: zmachine [--seed NUMBER] STORY

Plays a Z-machine story file of version 3, 4, 5 or 8.
--seed makes the story's random numbers repeatable.";

fn main() -> ExitCode {
    let mut story = None;
    let mut seed = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--seed" {
            seed = arguments.next().and_then(|number| number.parse().ok());
            if seed.is_none() {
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
    // Saved games default to the story's name with a different extension.
    let save_name = std::path::Path::new(&story)
        .with_extension("sav")
        .to_string_lossy()
        .into_owned();
    let mut machine = match Machine::new(bytes, save_name, seed) {
        Ok(machine) => machine,
        Err(error) => {
            eprintln!("zmachine: {story}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match machine.run() {
        Halt::Quit => ExitCode::SUCCESS,
        Halt::Fault(message) => {
            eprintln!("\nzmachine: the story stopped: {message}");
            ExitCode::FAILURE
        }
    }
}
