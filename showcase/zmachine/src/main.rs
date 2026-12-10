//! A Z-machine interpreter: plays Infocom's text adventures, and the many
//! written since in the same format, from the AmigaOS shell.
//!
//! The engine and the views are portable; everything the interpreter needs
//! from the machine goes through the traits of [`host`], which [`platform`]
//! implements for AmigaOS and for a development host.

mod engine;
mod host;
mod platform;
mod view;

use engine::{Halt, Io, Machine, with_extension};
use host::{Console, Storage, Terminal};
use std::io::IsTerminal;
use std::process::ExitCode;
use std::rc::Rc;
use view::ansi::Ansi;
use view::blorb::Blorb;
use view::screen::Screen;
use view::sound::Effects;
use view::v6::{self, V6};

const USAGE: &str = "Usage: zmachine [--seed NUMBER] [--screen 40|80] [--interpreter NUMBER]
                [--font NAME/SIZE] STORY

Plays a Z-machine story file of any version, 1 to 8, with the
pictures (version 6) and sounds of the Blorb file of the story's name
ending .blb.
--seed makes the story's random numbers repeatable.
--screen plays on a screen of its own, 40 or 80 columns wide. Version 6
always does, 80 columns (640 by 200 pixels) unless --screen 40 (320 by
200), with pictures from the Blorb file of the story's name ending .blb.
--interpreter tells the story it runs on another computer than an Amiga
(4), by Infocom's number, 1 to 11: Journey makes menus only for a
Macintosh (3).
--font sets version 6's text (font 1) in a font of the system's, such as
helvetica/9, rather than topaz 8.";

fn main() -> ExitCode {
    let mut story = None;
    let mut seed = None;
    let mut columns = None;
    let mut interpreter = None;
    let mut face = None;
    let mut arguments = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned());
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
        } else if argument == "--interpreter" {
            interpreter = arguments
                .next()
                .and_then(|number| number.parse::<u8>().ok())
                .filter(|number| (1..=11).contains(number));
            if interpreter.is_none() {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        } else if argument == "--font" {
            face = arguments.next().and_then(|font| {
                let (name, size) = font.rsplit_once('/')?;
                let size = size.parse::<u16>().ok().filter(|size| (1..=64).contains(size))?;
                let name = name.strip_suffix(".font").unwrap_or(name);
                (!name.is_empty()).then(|| (format!("{name}.font"), size))
            });
            if face.is_none() {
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
    let (input, output) = (
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    );
    // The console is taken over before the story loads, so that keys typed
    // meanwhile wait for the story rather than for the Shell.
    let mut console = input.then(platform::console);

    let mut files = platform::Files;
    let bytes = match files.read(&story) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("zmachine: cannot read {story}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = engine::check(&bytes) {
        eprintln!("zmachine: {story}: {error}");
        return ExitCode::FAILURE;
    }
    // Saved games default to the story's name with a different extension.
    let save_name = with_extension(&story, "sav");
    let version = bytes[0];
    if face.is_some() && version != 6 {
        eprintln!("zmachine: --font is for stories of version 6");
        return ExitCode::FAILURE;
    }
    // A version 6 story draws in pixels, so it always has a screen of its
    // own: 80 columns, as the stories were made for, unless asked for 40.
    let columns = columns.or((version == 6).then_some(80));
    // Pictures (version 6) and sounds from the Blorb file of the story's
    // name, if it is there.
    let blorb_name = with_extension(&story, "blb");
    let blorb = match files.read(&blorb_name) {
        Ok(data) => match Blorb::parse(data) {
            Ok(blorb) => Some(Rc::new(blorb)),
            Err(error) => {
                eprintln!("zmachine: {blorb_name}: {error}");
                return ExitCode::FAILURE;
            }
        },
        Err(_) => None,
    };
    let pictures = blorb.clone().filter(|_| version == 6);
    // The speaker is opened only for a story with sounds: it holds sound
    // channels other programs could use.
    let speaker = blorb
        .as_ref()
        .is_some_and(|blorb| blorb.has_sounds())
        .then(platform::speaker)
        .flatten();
    let sounds = Effects::new(speaker, blorb);
    let kind = v6::Story::of(&bytes);
    // Colours from version 5, the first that can ask for them, and the
    // mouse if the story asks for it (Flags 2, bit 5) and keys come from
    // the screen.
    let colours = version >= 5;
    let mouse = version >= 5 && input && bytes[0x11] & 0x20 != 0;
    let seed = seed.unwrap_or_else(platform::entropy);
    let play = |screen: Box<dyn Io + '_>| {
        let mut machine = Machine::new(
            bytes,
            save_name,
            seed,
            screen,
            Box::new(files),
            Box::new(sounds),
        );
        if let Some(number) = interpreter {
            machine.set_interpreter(number);
        }
        match machine.run() {
            Halt::Quit => ExitCode::SUCCESS,
            Halt::Fault(message) => {
                eprintln!("\nzmachine: the story stopped: {message}");
                ExitCode::FAILURE
            }
        }
    };

    // Keys typed before a screen of the program's own opened.
    let typed = |console: &mut Option<Box<dyn Console>>| {
        console.as_mut().map_or_else(Vec::new, |console| console.typed())
    };
    match columns {
        None if output && console.is_some() => play(Box::new(Screen::new(
            Some(Box::new(Ansi::new(console.take().unwrap()))),
            Box::new(platform::Stdio::default()),
            true,
            false,
            platform::encodable,
            version,
        ))),
        // Input or output redirected: a plain transcript.
        None => play(Box::new(Screen::new(
            None,
            Box::new(platform::Stdio::default()),
            false,
            true,
            platform::encodable,
            version,
        ))),
        // Version 6 on a screen of its own, keys and the mouse from its window.
        Some(columns) if version == 6 => platform::screen(columns, true, true, true, &mut || typed(&mut console), |device| {
            let font = match device.font() {
                Ok(font) => font,
                Err(error) => {
                    eprintln!("zmachine: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let face = match face.as_ref().map(|(name, size)| device.face(name, *size)).transpose() {
                Ok(face) => face,
                Err(error) => {
                    eprintln!("zmachine: {error}");
                    return ExitCode::FAILURE;
                }
            };
            play(Box::new(V6::new(
                device,
                columns * 8,
                200,
                columns / 40,
                font,
                face,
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
        Some(columns) => platform::screen(columns, colours, mouse, false, &mut || typed(&mut console), |device| {
            let terminal: Box<dyn Terminal + '_> = device;
            play(Box::new(Screen::new(
                Some(terminal),
                Box::new(platform::Stdio::default()),
                input,
                !output,
                platform::encodable,
                version,
            )))
        })
        .unwrap_or_else(|error| {
            eprintln!("zmachine: {error}");
            ExitCode::FAILURE
        }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn replaces_the_extension_of_the_file_name() {
        use crate::engine::with_extension as w;
        assert_eq!(w("zork1.z3", "sav"), "zork1.sav");
        assert_eq!(w("DH0:Games/zork0.z6", "blb"), "DH0:Games/zork0.blb");
        assert_eq!(w("CD0:infocom/arthur", "blb"), "CD0:infocom/arthur.blb");
        assert_eq!(w("a.b/story", "sav"), "a.b/story.sav");
        assert_eq!(w("RAM:.z5", "sav"), "RAM:.z5.sav");
        assert_eq!(w("x.tar.z5", "sav"), "x.tar.sav");
    }
}
