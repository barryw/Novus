//! The batch mode: `filer COPY`, `filer LIST` and `filer DELETE`, with the
//! arguments of each parsed by AmigaDOS's `ReadArgs`.

use crate::engine::{Engine, OpError};
use crate::entry::SortKey;
use crate::sys::{Libs, Parsed};
use crate::text::{self, file_part, join, protection_text, size_text};
use amiga_sys::Dos;
use amiga_sys::dos::Error;
use amiga_sys::types as t;

pub const USAGE: &str = "Usage: filer                                  the two-pane window
       filer COPY FROM/A,TO/A,ALL/S,QUIET/S   copy a file or, with ALL, a directory
       filer LIST DIR,PAT/K,SORT/K            list a directory; SORT is name, size or date
       filer DELETE FILE/M/A,ALL/S,FORCE/S    delete files, patterns and, with ALL, directories
       filer --selftest                       test the program without a user";

/// Copies `from` to `to`, or into `to` if that is a directory. `log` is told
/// each object. Returns how many objects were copied.
pub fn copy(engine: Engine<'_>, from: &str, to: &str, all: bool, log: &mut dyn FnMut(&str)) -> Result<u32, OpError> {
    let into = engine.stat(to).is_ok_and(|target| target.dir);
    let name = file_part(from);
    let target = if into && !name.is_empty() { join(to, name) } else { to.to_string() };
    engine.copy(from, &target, all, &mut |path| {
        log(path);
        !engine.interrupted()
    })
}

/// The lines of a directory listing: the entries whose names match
/// `pattern`, sorted by `key`, and a line of totals.
pub fn list(engine: Engine<'_>, dir: &str, pattern: Option<&str>, key: SortKey) -> Result<Vec<String>, OpError> {
    let mut entries = engine.read_dir(dir, key)?;
    if let Some(pattern) = pattern {
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        let mut matched = engine.matches(pattern, &names)?.into_iter();
        entries.retain(|_| matched.next() == Some(true));
    }
    let mut lines: Vec<String> = entries
        .iter()
        .map(|entry| {
            let size = if entry.dir { "<dir>".to_string() } else { size_text(entry.size) };
            format!("{:<24} {size:>7} {} {} {}", entry.name, engine.date_text(entry.stamp), protection_text(entry.protection), entry.comment).trim_end().to_string()
        })
        .collect();
    let (dirs, bytes) = (entries.iter().filter(|entry| entry.dir).count(), entries.iter().map(|entry| u64::from(entry.size)).sum::<u64>());
    let free = engine.space(dir).map_or(String::new(), |(free, total)| format!(", {}K of {}K free", free / 1024, total / 1024));
    lines.push(format!("{} files, {dirs} directories, {bytes} bytes{free}", entries.len() - dirs));
    Ok(lines)
}

/// Deletes each of `files`: a path, or a path whose last part is a pattern.
/// Returns how many objects were deleted.
pub fn delete(engine: Engine<'_>, files: &[String], all: bool, force: bool, log: &mut dyn FnMut(&str)) -> Result<u32, OpError> {
    let mut step = |path: &str| {
        log(path);
        !engine.interrupted()
    };
    let mut deleted = 0;
    for file in files {
        if engine.exists(file) {
            deleted += engine.delete(file, all, force, &mut step)?;
            continue;
        }
        let dir = text::parent(file).unwrap_or("");
        let entries = engine.read_dir(dir, SortKey::Name)?;
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        let matched = engine.matches(file_part(file), &names)?;
        if !matched.contains(&true) {
            return Err(OpError::Dos { doing: "delete", path: file.clone(), code: t::ERROR_OBJECT_NOT_FOUND as i32 });
        }
        for name in names.iter().zip(matched).filter(|pair| pair.1).map(|pair| pair.0) {
            deleted += engine.delete(&join(dir, name), all, force, &mut step)?;
        }
    }
    Ok(deleted)
}

/// Takes the command word off the arguments. The shell leaves the argument
/// line in the buffer of the input stream, where `ReadArgs` reads it; the
/// newline that ends it is left there.
fn skip_command(dos: &Dos) {
    let Some(input) = dos.Input() else { return };
    let mut started = false;
    while let Some(byte) = dos.FGetC(&input) {
        match byte {
            b'\n' => {
                dos.UnGetC(&input, Some(b'\n'));
                return;
            }
            b' ' | b'\t' if started => return,
            b' ' | b'\t' => {}
            _ => started = true,
        }
    }
}

fn missing() -> Error {
    Error { code: t::ERROR_REQUIRED_ARG_MISSING as i32 }
}

/// Runs the command `command` (in upper case) and returns the program's
/// return code: 0, 5 if interrupted, 10 if the operation failed, 20 for
/// arguments that do not fit the template.
pub fn run(libs: &Libs, command: &str) -> u8 {
    let engine = Engine { libs };
    let dos = &libs.dos;
    skip_command(dos);
    let mut say = |path: &str| println!("  {path}");
    let mut quiet = |_: &str| {};
    let parsed: Result<Result<String, OpError>, Error> = match command {
        "COPY" => Parsed::read(dos, c"FROM/A,TO/A,ALL/S,QUIET/S").and_then(|args| {
            let (from, to) = (args.text(0).ok_or(missing())?, args.text(1).ok_or(missing())?);
            let log: &mut dyn FnMut(&str) = if args.switch(3) { &mut quiet } else { &mut say };
            Ok(copy(engine, &from, &to, args.switch(2), log).map(|count| format!("{count} copied")))
        }),
        "LIST" => Parsed::read(dos, c"DIR,PAT/K,SORT/K").map(|args| {
            let key = match args.text(2) {
                Some(key) => SortKey::parse(&key).ok_or(OpError::Invalid(format!("SORT is name, size or date, not {key}")))?,
                None => SortKey::Name,
            };
            list(engine, &args.text(0).unwrap_or_default(), args.text(1).as_deref(), key).map(|lines| lines.join("\n"))
        }),
        _ => Parsed::read(dos, c"FILE/M/A,ALL/S,FORCE/S").map(|args| delete(engine, &args.many(0), args.switch(1), args.switch(2), &mut say).map(|count| format!("{count} deleted"))),
    };
    match parsed {
        Ok(Ok(summary)) => {
            println!("{summary}");
            t::RETURN_OK as u8
        }
        Ok(Err(OpError::Cancelled)) => {
            println!("***Break");
            t::RETURN_WARN as u8
        }
        Ok(Err(error)) => {
            println!("filer: {}", engine.describe(&error));
            t::RETURN_ERROR as u8
        }
        Err(error) => {
            println!("filer: {}\n{USAGE}", engine.describe(&OpError::Dos { doing: "read the arguments of", path: command.to_string(), code: error.code }));
            t::RETURN_FAIL as u8
        }
    }
}
