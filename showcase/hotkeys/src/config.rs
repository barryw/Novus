//! Bindings and the configuration file: pure text handling, tested on the
//! development machine as well.
//!
//! A configuration file has one binding per line, the hotkey in quotes and
//! then the action:
//!
//! ```text
//! "ctrl alt t" run NewShell
//! "ctrl alt m" insert Best regards,\nMaria
//! ```

use std::ffi::CString;
use std::fmt;

/// What a hotkey does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Run a shell command in the background.
    Run(String),
    /// Type text, as if on the keyboard.
    Insert(String),
    /// Bring the first window whose title starts with this to the front and activate it.
    Window(String),
    /// Bring the public screen of this name to the front.
    Screen(String),
    /// Send an ARexx command to a named port.
    Rexx { port: String, command: String },
}

/// A hotkey description, as `ParseIX` reads it, and its action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub keys: String,
    pub action: Action,
}

/// Why a line or an action could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// The hotkey is not in double quotes.
    Quotes,
    /// The hotkey is empty.
    NoKeys,
    /// The action names no known kind.
    UnknownAction,
    /// The action has nothing to act on.
    NoArgument,
    /// A `rexx` action needs a port and a command.
    NoCommand,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Quotes => "the hotkey must be in double quotes",
            Self::NoKeys => "the hotkey is empty",
            Self::UnknownAction => "the action must be run, insert, window, screen or rexx",
            Self::NoArgument => "the action has no argument",
            Self::NoCommand => "a rexx action needs a port and a command",
        })
    }
}

impl Action {
    /// Reads an action such as `run NewShell` or `rexx PORT COMMAND`.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let text = text.trim_start();
        let (kind, rest) = text.split_once([' ', '\t']).unwrap_or((text, ""));
        let rest = rest.trim();
        let make: fn(&str) -> Result<Self, ConfigError> = match kind.to_ascii_lowercase().as_str() {
            "run" => |rest| Ok(Action::Run(rest.to_string())),
            "insert" => |rest| Ok(Action::Insert(unescape(rest))),
            "window" => |rest| Ok(Action::Window(rest.to_string())),
            "screen" => |rest| Ok(Action::Screen(rest.to_string())),
            "rexx" => |rest| {
                let (port, command) = rest.split_once([' ', '\t']).ok_or(ConfigError::NoCommand)?;
                let command = command.trim_start();
                if command.is_empty() {
                    return Err(ConfigError::NoCommand);
                }
                Ok(Action::Rexx { port: port.to_string(), command: command.to_string() })
            },
            _ => return Err(ConfigError::UnknownAction),
        };
        if rest.is_empty() {
            return Err(ConfigError::NoArgument);
        }
        make(rest)
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(command) => write!(f, "run {command}"),
            Self::Insert(text) => write!(f, "insert {}", escape(text)),
            Self::Window(title) => write!(f, "window {title}"),
            Self::Screen(name) => write!(f, "screen {name}"),
            Self::Rexx { port, command } => write!(f, "rexx {port} {command}"),
        }
    }
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\" {}", self.keys, self.action)
    }
}

/// `\n`, `\t`, `\s` (a space, for the ends of the text) and `\\` in
/// inserted text; any other backslash stands for itself.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('s') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let last = text.chars().count().saturating_sub(1);
    for (index, c) in text.chars().enumerate() {
        match c {
            // A line is trimmed when read, so spaces at its ends are written out.
            ' ' if index == 0 || index == last => out.push_str("\\s"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

/// Reads one line: a binding, or `None` for a blank line or a `#` comment.
pub fn parse_line(line: &str) -> Result<Option<Binding>, ConfigError> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let rest = line.strip_prefix('"').ok_or(ConfigError::Quotes)?;
    let (keys, action) = rest.split_once('"').ok_or(ConfigError::Quotes)?;
    let keys = keys.trim();
    if keys.is_empty() {
        return Err(ConfigError::NoKeys);
    }
    Ok(Some(Binding { keys: keys.to_string(), action: Action::parse(action)? }))
}

/// Reads a whole file. Lines that cannot be read are returned with their
/// number, counted from 1, and the rest is still used.
pub fn parse(text: &str) -> (Vec<Binding>, Vec<(usize, ConfigError)>) {
    let mut bindings = Vec::new();
    let mut errors = Vec::new();
    for (index, line) in text.lines().enumerate() {
        match parse_line(line) {
            Ok(Some(binding)) => bindings.push(binding),
            Ok(None) => {}
            Err(error) => errors.push((index + 1, error)),
        }
    }
    (bindings, errors)
}

/// Writes a file that [`parse`] reads back to the same bindings. `header`
/// becomes a comment line.
pub fn format(bindings: &[Binding], header: &str) -> String {
    let mut out = format!("# {header}\n");
    for binding in bindings {
        out.push_str(&binding.to_string());
        out.push('\n');
    }
    out
}

/// AmigaOS text is ISO 8859-1: one byte per character.
pub fn from_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| byte as char).collect()
}

/// The bytes of a string in ISO 8859-1; `?` for what that cannot hold.
pub fn to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
}

/// A C string in ISO 8859-1, cut at the first NUL should there be one.
pub fn c_string(text: &str) -> CString {
    let mut bytes = to_latin1(text);
    if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(end);
    }
    CString::new(bytes).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let binding = parse_line("  \"ctrl alt t\"   run NewShell CON:0/0/400/100/Shell ").unwrap().unwrap();
        assert_eq!(binding.keys, "ctrl alt t");
        assert_eq!(binding.action, Action::Run("NewShell CON:0/0/400/100/Shell".into()));
        assert_eq!(parse_line("# comment"), Ok(None));
        assert_eq!(parse_line("   "), Ok(None));
        assert_eq!(parse_line("ctrl t run x"), Err(ConfigError::Quotes));
        assert_eq!(parse_line("\"ctrl t run x"), Err(ConfigError::Quotes));
        assert_eq!(parse_line("\" \" run x"), Err(ConfigError::NoKeys));
        assert_eq!(parse_line("\"f1\" fly away"), Err(ConfigError::UnknownAction));
        assert_eq!(parse_line("\"f1\" run"), Err(ConfigError::NoArgument));
        assert_eq!(parse_line("\"f1\" rexx PORT"), Err(ConfigError::NoCommand));
        assert_eq!(parse_line("\"f1\" REXX PORT  say hi").unwrap().unwrap().action, Action::Rexx { port: "PORT".into(), command: "say hi".into() });
    }

    #[test]
    fn insert_escapes() {
        let action = Action::parse(r"insert a\tb\\n\n\q\").unwrap();
        assert_eq!(action, Action::Insert("a\tb\\n\n\\q\\".into()));
        assert_eq!(Action::parse(&action.to_string()).unwrap(), action);
    }

    #[test]
    fn round_trip() {
        let bindings = vec![
            Binding { keys: "ctrl alt t".into(), action: Action::Run("NewShell".into()) },
            Binding { keys: "rawkey lcommand f1".into(), action: Action::Insert(" Gr\u{fc}\u{df}e,\n\tMaria \\ ".into()) },
            Binding { keys: "alt w".into(), action: Action::Window("Workbench".into()) },
            Binding { keys: "alt s".into(), action: Action::Screen("Workbench".into()) },
            Binding { keys: "alt r".into(), action: Action::Rexx { port: "HOTKEYS".into(), command: "ADD \"f1\" \"run x\"".into() } },
        ];
        let text = format(&bindings, "test");
        assert!(text.starts_with("# test\n"));
        assert_eq!(parse(&text), (bindings, Vec::new()));
    }

    #[test]
    fn bad_lines_are_numbered() {
        let (bindings, errors) = parse("\"f1\" run a\nnonsense\n\n\"f2\" jump\n\"f3\" screen X\n");
        assert_eq!(bindings.len(), 2);
        assert_eq!(errors, vec![(2, ConfigError::Quotes), (4, ConfigError::UnknownAction)]);
    }

    #[test]
    fn latin1() {
        assert_eq!(to_latin1("a\u{e9}\u{20ac}"), [b'a', 0xe9, b'?']);
        assert_eq!(from_latin1(&[b'a', 0xe9]), "a\u{e9}");
        assert_eq!(c_string("ab\0cd").as_bytes(), b"ab");
    }
}
