//! The commands of the `HOTKEYS` ARexx port: pure text handling, tested on
//! the development machine as well.

/// One command, as received in an ARexx message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `LIST`: every binding, one per line, numbered from 1.
    List,
    /// `ADD "<keys>" "<action>"`.
    Add { keys: String, action: String },
    /// `REMOVE n`.
    Remove(usize),
    /// `ENABLE`: hotkeys work.
    Enable,
    /// `DISABLE`: hotkeys are ignored.
    Disable,
    /// `TRIGGER n`: perform the action of binding `n`.
    Trigger(usize),
    /// `SAVE`: write the configuration file.
    Save,
    /// `QUIT`.
    Quit,
    /// `VERSION`.
    Version,
}

/// What a failed command sets as its secondary result, with return code 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Failure {
    UnknownCommand = 1,
    BadArguments = 2,
    NoSuchBinding = 3,
    BadHotkey = 4,
    BadAction = 5,
    CannotSave = 6,
    ActionFailed = 7,
}

/// The reply to a command: its result string, or why it failed.
pub type Reply = Result<Option<String>, Failure>;

/// Splits a command line into words. A word in double quotes may hold
/// spaces, and `""` inside it is one quote. `None` for a quote left open.
pub fn words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = chars.peek() else { return Some(words) };
        let mut word = String::new();
        if first == '"' {
            chars.next();
            loop {
                match chars.next()? {
                    '"' if chars.next_if_eq(&'"').is_some() => word.push('"'),
                    '"' => break,
                    c => word.push(c),
                }
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                word.push(c);
            }
        }
        words.push(word);
    }
}

/// Reads a command line. Command names are not case sensitive.
pub fn parse(line: &str) -> Result<Command, Failure> {
    let words = words(line).ok_or(Failure::BadArguments)?;
    let (name, arguments) = words.split_first().ok_or(Failure::UnknownCommand)?;
    let number = || match arguments {
        [number] => number.parse::<usize>().ok().filter(|&number| number > 0).ok_or(Failure::BadArguments),
        _ => Err(Failure::BadArguments),
    };
    let command = match name.to_ascii_uppercase().as_str() {
        "ADD" => match arguments {
            [keys, action] => return Ok(Command::Add { keys: keys.clone(), action: action.clone() }),
            _ => return Err(Failure::BadArguments),
        },
        "REMOVE" => return number().map(Command::Remove),
        "TRIGGER" => return number().map(Command::Trigger),
        "LIST" => Command::List,
        "ENABLE" => Command::Enable,
        "DISABLE" => Command::Disable,
        "SAVE" => Command::Save,
        "QUIT" => Command::Quit,
        "VERSION" => Command::Version,
        _ => return Err(Failure::UnknownCommand),
    };
    if arguments.is_empty() { Ok(command) } else { Err(Failure::BadArguments) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_words() {
        assert_eq!(words("  add \"ctrl alt t\"  \"run Echo \"\"hi\"\"\" x "), Some(vec!["add".into(), "ctrl alt t".into(), "run Echo \"hi\"".into(), "x".into()]));
        assert_eq!(words(""), Some(vec![]));
        assert_eq!(words("\"\""), Some(vec![String::new()]));
        assert_eq!(words("add \"open"), None);
    }

    #[test]
    fn commands() {
        assert_eq!(parse("list"), Ok(Command::List));
        assert_eq!(parse(" Version "), Ok(Command::Version));
        assert_eq!(parse("ADD \"ctrl t\" \"run NewShell\""), Ok(Command::Add { keys: "ctrl t".into(), action: "run NewShell".into() }));
        assert_eq!(parse("remove 3"), Ok(Command::Remove(3)));
        assert_eq!(parse("TRIGGER 12"), Ok(Command::Trigger(12)));
        for command in [Command::Enable, Command::Disable, Command::Save, Command::Quit] {
            assert_eq!(parse(&format!("{command:?}")), Ok(command));
        }
    }

    #[test]
    fn failures() {
        assert_eq!(parse(""), Err(Failure::UnknownCommand));
        assert_eq!(parse("dance"), Err(Failure::UnknownCommand));
        assert_eq!(parse("list all"), Err(Failure::BadArguments));
        assert_eq!(parse("add \"ctrl t\""), Err(Failure::BadArguments));
        assert_eq!(parse("add \"ctrl t\" run NewShell"), Err(Failure::BadArguments));
        assert_eq!(parse("remove"), Err(Failure::BadArguments));
        assert_eq!(parse("remove 0"), Err(Failure::BadArguments));
        assert_eq!(parse("trigger x"), Err(Failure::BadArguments));
        assert_eq!(parse("add \"open"), Err(Failure::BadArguments));
    }
}
