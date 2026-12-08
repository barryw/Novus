//! ARexx host ports: commands with ReadArgs-style templates.
#![cfg_attr(target_arch = "m68k", doc = include_str!("guide.md"))]

#[cfg(target_arch = "m68k")]
mod host;
#[cfg(target_arch = "m68k")]
pub use host::{CTRL_C, Host, HostError, Rexx};

use crate::handler::{from_latin1, to_latin1};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// `RC` of a command that worked.
pub const RC_OK: i32 = 0;
/// `RC` of a warning.
pub const RC_WARN: i32 = 5;
/// `RC` of a command that failed.
pub const RC_ERROR: i32 = 10;
/// `RC` of a severe failure.
pub const RC_FATAL: i32 = 20;

const ERROR_BAD_TEMPLATE: i32 = 114;
const ERROR_BAD_NUMBER: i32 = 115;
const ERROR_REQUIRED_ARG_MISSING: i32 = 116;
const ERROR_KEY_NEEDS_ARG: i32 = 117;
const ERROR_TOO_MANY_ARGS: i32 = 118;
const ERROR_UNMATCHED_QUOTES: i32 = 119;
/// `RC2` of a command the host does not have, with `RC` [`RC_ERROR`].
pub const ERROR_ACTION_NOT_KNOWN: i32 = 209;

/// A failed command: `RC` and the secondary code `RC2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RexxError {
    /// Primary return code, `RC` in the script: 5, 10, or 20 by convention.
    pub rc: i32,
    /// Secondary code, `RC2` in the script.
    pub rc2: i32,
}

impl RexxError {
    /// `RC` 5, a warning.
    pub const fn warn(rc2: i32) -> Self { Self { rc: RC_WARN, rc2 } }
    /// `RC` 10, the command failed.
    pub const fn error(rc2: i32) -> Self { Self { rc: RC_ERROR, rc2 } }
    /// `RC` 20, a severe failure.
    pub const fn fail(rc2: i32) -> Self { Self { rc: RC_FATAL, rc2 } }
}

/// What a command answers: its `RESULT` string, if any, or its error.
pub type Reply = Result<Option<String>, RexxError>;

/// A return type an ARexx command may have.
#[diagnostic::on_unimplemented(
    message = "an ARexx command cannot return `{Self}`",
    note = "return (), String, &str, an integer, bool, Option of one of these, or Result<_, RexxError>"
)]
pub trait IntoReply {
    /// The command's answer.
    fn into_reply(self) -> Reply;
}

impl IntoReply for () {
    fn into_reply(self) -> Reply { Ok(None) }
}
impl IntoReply for String {
    fn into_reply(self) -> Reply { Ok(Some(self)) }
}
impl IntoReply for &str {
    fn into_reply(self) -> Reply { Ok(Some(self.into())) }
}
/// ARexx truth values: `1` and `0`.
impl IntoReply for bool {
    fn into_reply(self) -> Reply { Ok(Some(if self { "1" } else { "0" }.into())) }
}
macro_rules! integer_reply {
    ($($type:ty),*) => {$(
        impl IntoReply for $type {
            fn into_reply(self) -> Reply { Ok(Some(self.to_string())) }
        }
    )*};
}
integer_reply!(i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);
impl<T: IntoReply> IntoReply for Option<T> {
    fn into_reply(self) -> Reply { self.map_or(Ok(None), IntoReply::into_reply) }
}
impl<T: IntoReply> IntoReply for Result<T, RexxError> {
    fn into_reply(self) -> Reply { self.and_then(IntoReply::into_reply) }
}

/// One command of a host: its name and ReadArgs template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// Command word, matched without regard to case.
    pub name: &'static str,
    /// ReadArgs template of its arguments, such as `NAME/A,COUNT/N,QUIET/S`.
    pub template: &'static str,
}

/// The commands of an ARexx host. `#[arexx_host]` implements it for the
/// type of the `impl` block it marks; [`dispatch`] runs a command line.
pub trait Commands {
    /// Public port name; taken names get `.1`, `.2`, and so on.
    const PORT: &'static str;
    /// The commands, in the order [`Commands::call`] numbers them.
    const COMMANDS: &'static [Command];
    /// Runs command `index` with arguments matched to its template.
    fn call(&mut self, index: usize, args: &Args) -> Reply;
}

/// Runs one command line, such as `ADD 2 TO 3`: finds the command by its
/// first word, matches the rest to its template, and calls it. An unknown
/// command is `RC` 10 with `RC2` [`ERROR_ACTION_NOT_KNOWN`]; arguments that
/// do not fit the template are `RC` 10 with the DOS error ReadArgs would
/// set (114 to 119) as `RC2`.
pub fn dispatch<C: Commands>(app: &mut C, line: &str) -> Reply {
    let line = line.trim_start();
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let index = C::COMMANDS.iter().position(|command| command.name.eq_ignore_ascii_case(name))
        .ok_or(RexxError::error(ERROR_ACTION_NOT_KNOWN))?;
    let args = Args::parse(C::COMMANDS[index].template, rest)?;
    app.call(index, &args)
}

/// Runs a command that arrived as ARexx bytes (ISO-8859-1) and encodes
/// its result the same way.
pub fn dispatch_bytes<C: Commands>(app: &mut C, line: &[u8]) -> Result<Option<Vec<u8>>, RexxError> {
    dispatch(app, &from_latin1(line)).map(|result| result.map(|text| to_latin1(&text)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Missing,
    Text(String),
    Number(i32),
    Switch,
    Multi(Vec<String>),
}

/// Arguments matched to a template, by item number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    values: Vec<Value>,
}

#[derive(Default)]
struct Item<'t> {
    names: Vec<&'t str>,
    required: bool,
    keyword: bool,
    switch: bool,
    number: bool,
    multi: bool,
    rest: bool,
}

fn items(template: &str) -> Result<Vec<Item<'_>>, RexxError> {
    let bad = RexxError::error(ERROR_BAD_TEMPLATE);
    if template.is_empty() {
        return Ok(Vec::new());
    }
    template.split(',').map(|text| {
        let mut parts = text.split('/');
        let mut item = Item { names: parts.next().unwrap_or("").split('=').collect(), ..Item::default() };
        if item.names.iter().any(|name| name.is_empty()) {
            return Err(bad);
        }
        for modifier in parts {
            let flag = match modifier.to_ascii_uppercase().as_str() {
                "A" => &mut item.required,
                "K" => &mut item.keyword,
                "S" => &mut item.switch,
                "N" => &mut item.number,
                "M" => &mut item.multi,
                "F" => &mut item.rest,
                _ => return Err(bad),
            };
            *flag = true;
        }
        Ok(item)
    }).collect()
}

struct Token {
    text: String,
    quoted: bool,
    start: usize,
}

/// Splits a command line as ReadArgs does: blanks separate arguments;
/// a quote at the start of one, or after `KEY=`, quotes it, where `*"`,
/// `**`, `*n`, and `*e` are a quote, a star, a newline, and escape.
fn tokens(line: &str) -> Result<Vec<Token>, RexxError> {
    let mut tokens = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some(&(start, first)) = chars.peek() {
        if first.is_whitespace() {
            chars.next();
            continue;
        }
        let (mut text, mut quoting) = (String::new(), false);
        let quoted = first == '"';
        while let Some(&(_, c)) = chars.peek() {
            if !quoting && c.is_whitespace() {
                break;
            }
            chars.next();
            match c {
                '"' if quoting => {
                    quoting = false;
                    if quoted {
                        break;
                    }
                }
                '"' if text.is_empty() || (text.ends_with('=') && text.matches('=').count() == 1) => quoting = true,
                '*' if quoting => match chars.next().map(|(_, escaped)| escaped) {
                    Some('n' | 'N') => text.push('\n'),
                    Some('e' | 'E') => text.push('\x1b'),
                    Some(escaped) => text.push(escaped),
                    None => return Err(RexxError::error(ERROR_UNMATCHED_QUOTES)),
                },
                _ => text.push(c),
            }
        }
        if quoting {
            return Err(RexxError::error(ERROR_UNMATCHED_QUOTES));
        }
        tokens.push(Token { text, quoted, start });
    }
    Ok(tokens)
}

fn store(value: &mut Value, item: &Item<'_>, text: String) -> Result<(), RexxError> {
    if item.multi {
        match value {
            Value::Multi(list) => list.push(text),
            _ => *value = Value::Multi(alloc::vec![text]),
        }
    } else if item.number {
        let digits = text.strip_prefix('+').unwrap_or(&text);
        *value = Value::Number(digits.parse().map_err(|_| RexxError::error(ERROR_BAD_NUMBER))?);
    } else {
        *value = Value::Text(text);
    }
    Ok(())
}

impl Args {
    /// Matches `line` to a ReadArgs `template` (`A`, `K`, `S`, `N`, `M`,
    /// and `F` modifiers; `=` aliases). A keyword may be followed by its
    /// value or `=value`; other arguments fill the remaining items in order,
    /// and a multiple item gives its last values to required items after
    /// it. Errors are `RC` 10 with the DOS error code ReadArgs would set.
    pub fn parse(template: &str, line: &str) -> Result<Self, RexxError> {
        let items = items(template)?;
        let tokens = tokens(line)?;
        let mut values = alloc::vec![Value::Missing; items.len()];
        let mut next = 0;
        while let Some(token) = tokens.get(next) {
            next += 1;
            let (key, inline) = match token.text.split_once('=') {
                Some((key, value)) if !token.quoted => (key, Some(value)),
                _ => (token.text.as_str(), None),
            };
            let keyword = (!token.quoted).then(|| items.iter()
                .position(|item| item.names.iter().any(|name| name.eq_ignore_ascii_case(key)))).flatten();
            let (slot, text) = if let Some(slot) = keyword {
                let item = &items[slot];
                if item.switch {
                    if inline.is_some() {
                        return Err(RexxError::error(ERROR_TOO_MANY_ARGS));
                    }
                    values[slot] = Value::Switch;
                    continue;
                }
                if item.rest {
                    let start = match (inline, tokens.get(next)) {
                        (Some(_), _) => token.start + key.len() + 1,
                        (None, Some(value)) => value.start,
                        (None, None) => line.len(),
                    };
                    let text = line[start..].trim_end();
                    if text.is_empty() {
                        return Err(RexxError::error(ERROR_KEY_NEEDS_ARG));
                    }
                    values[slot] = Value::Text(text.into());
                    break;
                }
                let text = match inline {
                    Some(value) => value.into(),
                    None => {
                        let value = tokens.get(next).ok_or(RexxError::error(ERROR_KEY_NEEDS_ARG))?;
                        next += 1;
                        value.text.clone()
                    }
                };
                (slot, text)
            } else {
                let slot = items.iter().zip(&values)
                    .position(|(item, value)| !item.keyword && !item.switch && (item.multi || *value == Value::Missing))
                    .ok_or(RexxError::error(ERROR_TOO_MANY_ARGS))?;
                if items[slot].rest {
                    values[slot] = Value::Text(line[token.start..].trim_end().into());
                    break;
                }
                (slot, token.text.clone())
            };
            store(&mut values[slot], &items[slot], text)?;
        }
        if let Some(multi) = items.iter().position(|item| item.multi) {
            for slot in (multi + 1..items.len()).rev() {
                let item = &items[slot];
                if item.required && !item.keyword && !item.switch && values[slot] == Value::Missing {
                    let taken = match &mut values[multi] {
                        // A required multiple item keeps one value.
                        Value::Multi(list) if list.len() > usize::from(items[multi].required) => list.pop(),
                        _ => None,
                    };
                    if let Some(text) = taken {
                        store(&mut values[slot], item, text)?;
                    }
                }
            }
        }
        if items.iter().zip(&values).any(|(item, value)| item.required && *value == Value::Missing) {
            return Err(RexxError::error(ERROR_REQUIRED_ARG_MISSING));
        }
        Ok(Self { values })
    }

    /// The text of item `index`, if given.
    pub fn text(&self, index: usize) -> Option<&str> {
        match self.values.get(index) { Some(Value::Text(text)) => Some(text), _ => None }
    }

    /// The number of `/N` item `index`, if given.
    pub fn number(&self, index: usize) -> Option<i32> {
        match self.values.get(index) { Some(Value::Number(number)) => Some(*number), _ => None }
    }

    /// Whether `/S` item `index` was given.
    pub fn switch(&self, index: usize) -> bool {
        self.values.get(index) == Some(&Value::Switch)
    }

    /// The values of `/M` item `index`; empty if none.
    pub fn multi(&self, index: usize) -> &[String] {
        match self.values.get(index) { Some(Value::Multi(list)) => list, _ => &[] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: i32) -> RexxError { RexxError::error(code) }

    #[test]
    fn matches_positional_keyword_and_switch_items() {
        let args = Args::parse("NAME/A,COUNT/N,QUIET/S", "hello 3 quiet").unwrap();
        assert_eq!((args.text(0), args.number(1), args.switch(2)), (Some("hello"), Some(3), true));
        let args = Args::parse("NAME/A,COUNT/N,QUIET/S", "COUNT=-7 \"two words\"").unwrap();
        assert_eq!((args.text(0), args.number(1), args.switch(2)), (Some("two words"), Some(-7), false));
        let args = Args::parse("FROM,TO/K", "to b a").unwrap();
        assert_eq!((args.text(0), args.text(1)), (Some("a"), Some("b")));
        let args = Args::parse("NAME=N/A", "n=x").unwrap();
        assert_eq!(args.text(0), Some("x"));
        let args = Args::parse("NAME/K", "NAME=\"a b\"").unwrap();
        assert_eq!(args.text(0), Some("a b"));
        assert_eq!(Args::parse("A,B", "\"B\" x").unwrap().text(0), Some("B"));
        assert_eq!(Args::parse("", "").unwrap().text(0), None);
    }

    #[test]
    fn handles_quotes_and_escapes() {
        let args = Args::parse("TEXT/A", "\"say *\"hi*\" ** *n\"").unwrap();
        assert_eq!(args.text(0), Some("say \"hi\" * \n"));
        assert_eq!(Args::parse("TEXT", "\"open").unwrap_err(), error(ERROR_UNMATCHED_QUOTES));
        assert_eq!(Args::parse("TEXT", "a\"b").unwrap().text(0), Some("a\"b"));
    }

    #[test]
    fn takes_multiple_and_rest_of_line() {
        let args = Args::parse("FILES/M,TO/A", "a b c d").unwrap();
        assert_eq!((args.multi(0), args.text(1)), (&["a".to_string(), "b".into(), "c".into()][..], Some("d")));
        assert_eq!(Args::parse("FILES/M", "").unwrap().multi(0), &[] as &[String]);
        assert_eq!(Args::parse("FILES/M/A,TO/A", "a").unwrap_err(), error(ERROR_REQUIRED_ARG_MISSING));
        let args = Args::parse("TEXT/F", "  hello \"big\"  world  ").unwrap();
        assert_eq!(args.text(0), Some("hello \"big\"  world"));
        let args = Args::parse("N/N,TEXT/K/F", "TEXT  rest of it ").unwrap();
        assert_eq!(args.text(1), Some("rest of it"));
        assert_eq!(Args::parse("TEXT/K/F", "TEXT=a b").unwrap().text(0), Some("a b"));
    }

    #[test]
    fn reports_readargs_errors() {
        assert_eq!(Args::parse("NAME/A", "").unwrap_err(), error(ERROR_REQUIRED_ARG_MISSING));
        assert_eq!(Args::parse("N/N", "x").unwrap_err(), error(ERROR_BAD_NUMBER));
        assert_eq!(Args::parse("N/N", "99999999999").unwrap_err(), error(ERROR_BAD_NUMBER));
        assert_eq!(Args::parse("A", "x y").unwrap_err(), error(ERROR_TOO_MANY_ARGS));
        assert_eq!(Args::parse("A/K", "a").unwrap_err(), error(ERROR_KEY_NEEDS_ARG));
        assert_eq!(Args::parse("Q/S", "q=1").unwrap_err(), error(ERROR_TOO_MANY_ARGS));
        assert_eq!(Args::parse("A/X", "").unwrap_err(), error(ERROR_BAD_TEMPLATE));
        assert_eq!(Args::parse("A,,B", "").unwrap_err(), error(ERROR_BAD_TEMPLATE));
    }

    struct Counter(i32);

    impl Commands for Counter {
        const PORT: &'static str = "COUNTER";
        const COMMANDS: &'static [Command] = &[
            Command { name: "ADD", template: "N/A/N" },
            Command { name: "FAIL", template: "" },
        ];
        fn call(&mut self, index: usize, args: &Args) -> Reply {
            match index {
                0 => { self.0 += args.number(0).unwrap_or_default(); self.0.into_reply() }
                _ => Err(RexxError::warn(42)),
            }
        }
    }

    #[test]
    fn dispatches_by_command_word() {
        let mut counter = Counter(1);
        assert_eq!(dispatch(&mut counter, "  add 4"), Ok(Some("5".into())));
        assert_eq!(dispatch(&mut counter, "ADD"), Err(error(ERROR_REQUIRED_ARG_MISSING)));
        assert_eq!(dispatch(&mut counter, "fail"), Err(RexxError::warn(42)));
        assert_eq!(dispatch(&mut counter, "nope 1"), Err(error(ERROR_ACTION_NOT_KNOWN)));
        assert_eq!(dispatch(&mut counter, ""), Err(error(ERROR_ACTION_NOT_KNOWN)));
        assert_eq!(dispatch_bytes(&mut counter, b"ADD 1"), Ok(Some(b"6".to_vec())));
    }
}
