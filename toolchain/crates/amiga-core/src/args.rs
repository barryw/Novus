//! Shell arguments and icon tool types.
//!
//! [`ReadArgs`] parses a command line by an AmigaDOS template with
//! `dos.library` `ReadArgs`, as Shell commands do; [`ToolTypes`] reads a
//! program's icon tool types. Both are derived for a struct with
//! `#[derive(ReadArgs)]` and `#[derive(ToolTypes)]` from the `amiga` crate,
//! and the two can share one struct: [`from_shell_or_icon`] reads whichever
//! the program was started with.
//!
//! Errors carry the AmigaDOS error code, so they print as `PrintFault`
//! would: `required argument missing`, `bad number`, and so on. A tool type
//! with a wrong value reports the same code as `ReadArgs` does for that
//! mistake, with the tool type's name.

extern crate alloc;

use alloc::{ffi::CString, string::String, vec::Vec};
use core::{ffi::CStr, fmt};

/// Quotes complete argv for `SystemTagList`, refusing Shell expansion and line controls.
pub(crate) fn quote_shell_argv(parts: &[&CStr]) -> Option<Vec<u8>> {
    if parts.is_empty() { return None; }
    let mut size = 1usize;
    for part in parts {
        let bytes = part.to_bytes();
        if bytes.is_empty() || bytes.iter().any(|byte| matches!(byte, b'\n' | b'\r' | b'`' | b'$' | 0x1b)) {
            return None;
        }
        size = size.checked_add(bytes.len())?.checked_add(bytes.iter().filter(|byte| matches!(byte, b'*' | b'"')).count())?.checked_add(3)?;
    }
    let mut command = Vec::new();
    command.try_reserve_exact(size).ok()?;
    for (index, part) in parts.iter().enumerate() {
        if index != 0 { command.push(b' '); }
        command.push(b'"');
        for &byte in part.to_bytes() {
            if matches!(byte, b'*' | b'"') { command.push(b'*'); }
            command.push(byte);
        }
        command.push(b'"');
    }
    command.push(0);
    Some(command)
}

/// Encodes text as a NUL-terminated AmigaOS Latin-1 string for DOS calls.
/// Returns `None` on embedded NUL, an unrepresentable character, or allocation failure.
/// This preserves the original bytes of names decoded by [`parse_command_line`].
pub fn latin1_cstring(text: &str) -> Option<CString> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(text.len().checked_add(1)?).ok()?;
    for c in text.chars() {
        bytes.push(u8::try_from(c).ok()?);
    }
    CString::new(bytes).ok()
}

/// Splits AmigaDOS Shell arguments, including quoted names and `*` escapes.
pub fn parse_command_line(line: &[u8]) -> Vec<String> {
    parse_command_bytes(line).into_iter().map(|bytes| bytes.into_iter().map(char::from).collect()).collect()
}

/// Splits AmigaDOS Shell arguments without recoding AmigaOS Latin-1 path bytes.
pub fn parse_command_bytes(line: &[u8]) -> Vec<Vec<u8>> {
    let mut args = Vec::new();
    let mut pos = 0;
    while pos < line.len() {
        if matches!(line[pos], b' ' | b'\t' | b'\n' | b'\r' | 0) {
            pos += 1;
            continue;
        }
        let quoted = line[pos] == b'"';
        if quoted {
            pos += 1;
        }
        let mut arg = Vec::new();
        while pos < line.len() {
            let byte = line[pos];
            if (quoted && byte == b'"')
                || (!quoted && matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0))
            {
                break;
            }
            pos += 1;
            let byte = if quoted && byte == b'*' && pos < line.len() {
                let escaped = line[pos];
                pos += 1;
                match escaped {
                    b'n' | b'N' => b'\n',
                    b'e' | b'E' => 0x1b,
                    other => other,
                }
            } else {
                byte
            };
            arg.push(byte);
        }
        if quoted && pos < line.len() && line[pos] == b'"' {
            pos += 1;
        }
        args.push(arg);
    }
    args
}

/// The most options a template may have (`MAX_TEMPLATE_ITEMS`).
pub const MAX_OPTIONS: usize = 100;

const ERROR_BAD_NUMBER: i32 = 115;
const ERROR_REQUIRED_ARG_MISSING: i32 = 116;
const ERROR_KEY_NEEDS_ARG: i32 = 117;

/// What one template option holds, which decides its modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgKind {
    /// A string.
    String,
    /// A decimal number, `/N`.
    Number,
    /// A switch, `/S`: off unless its keyword is given.
    Switch,
    /// A toggle, `/T`: its keyword and `YES`, `NO`, `ON` or `OFF`. The
    /// value is what it is when the keyword is not given.
    Toggle(bool),
    /// Any number of strings, `/M`.
    Strings,
    /// Any number of numbers, `/M/N`.
    Numbers,
}

/// One option of a `ReadArgs` template. `#[derive(ReadArgs)]` makes one per
/// field.
#[derive(Clone, Copy, Debug)]
pub struct ArgSpec {
    /// The keyword.
    pub name: &'static str,
    /// Other keywords for the option, written before it: `S=SIZE`.
    pub aliases: &'static [&'static str],
    /// What the option holds.
    pub kind: ArgKind,
    /// `/A`: the option must be given.
    pub required: bool,
    /// `/K`: the value is taken only after the keyword.
    pub keyword: bool,
    /// `/F`: the value is the rest of the line.
    pub rest: bool,
}

fn is_keyword(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// The `ReadArgs` template for `specs`, such as `FILE/A/M,QUIET/S,S=SIZE/N/K`.
/// `None` when there are no options or more than [`MAX_OPTIONS`], more than
/// one takes many values, a keyword has a character other than a letter,
/// digit, `_` or `-`, or a switch, toggle or list has `/A`, `/K` or `/F`
/// that it cannot take.
pub fn template(specs: &[ArgSpec]) -> Option<String> {
    let multiple = |spec: &&ArgSpec| matches!(spec.kind, ArgKind::Strings | ArgKind::Numbers);
    if specs.is_empty() || specs.len() > MAX_OPTIONS || specs.iter().filter(multiple).count() > 1 {
        return None;
    }
    let mut template = String::new();
    for spec in specs {
        let flag = matches!(spec.kind, ArgKind::Switch | ArgKind::Toggle(_));
        if (flag && (spec.required || spec.keyword)) || (spec.rest && (spec.kind != ArgKind::String || spec.keyword)) {
            return None;
        }
        if !template.is_empty() {
            template.push(',');
        }
        for alias in spec.aliases {
            if !is_keyword(alias) {
                return None;
            }
            template.push_str(alias);
            template.push('=');
        }
        if !is_keyword(spec.name) {
            return None;
        }
        template.push_str(spec.name);
        if spec.required {
            template.push_str("/A");
        }
        template.push_str(match spec.kind {
            ArgKind::String => "",
            ArgKind::Number => "/N",
            ArgKind::Switch => "/S",
            ArgKind::Toggle(_) => "/T",
            ArgKind::Strings => "/M",
            ArgKind::Numbers => "/M/N",
        });
        if spec.keyword {
            template.push_str("/K");
        }
        if spec.rest {
            template.push_str("/F");
        }
    }
    Some(template)
}

/// Why arguments or tool types could not be read: an AmigaDOS error code
/// and, for a tool type, its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgsError {
    code: i32,
    tool_type: Option<&'static str>,
}

impl ArgsError {
    /// The AmigaDOS error code, as `IoErr` reports it, such as 116,
    /// `ERROR_REQUIRED_ARG_MISSING`.
    pub fn code(&self) -> i32 {
        self.code
    }

    /// The tool type whose value was missing or wrong; `None` for a
    /// command line.
    pub fn tool_type(&self) -> Option<&'static str> {
        self.tool_type
    }
}

impl fmt::Display for ArgsError {
    /// The text `PrintFault` prints for the code, after the tool type's
    /// name; `AmigaDOS error N` where there is no text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.tool_type {
            write!(f, "{name}: ")?;
        }
        #[cfg(target_arch = "m68k")]
        if let Some(text) = os::fault(self.code).as_deref() {
            return f.write_str(text);
        }
        write!(f, "AmigaDOS error {}", self.code)
    }
}

impl core::error::Error for ArgsError {}

// Only ReadArgs on the Amiga makes values.
#[cfg_attr(not(target_arch = "m68k"), allow(dead_code))]
#[derive(Debug)]
enum Value {
    Absent,
    String(String),
    Number(i32),
    Switch(bool),
    Strings(Vec<String>),
    Numbers(Vec<i32>),
}

/// The values `ReadArgs` parsed, one per template option in order, for
/// [`ReadArgs::from_arg_values`]. Each is taken once; one taken again, or
/// taken as another kind, is absent.
#[derive(Debug)]
pub struct ArgValues(Vec<Value>);

impl ArgValues {
    fn take(&mut self, index: usize) -> Value {
        self.0.get_mut(index).map_or(Value::Absent, |value| core::mem::replace(value, Value::Absent))
    }

    /// A string option; `None` when it was not given.
    pub fn string(&mut self, index: usize) -> Option<String> {
        match self.take(index) {
            Value::String(value) => Some(value),
            _ => None,
        }
    }

    /// A string option, or `default` when it was not given.
    pub fn string_or(&mut self, index: usize, default: &str) -> String {
        self.string(index).unwrap_or_else(|| default.into())
    }

    /// A `/N` option; `None` when it was not given.
    pub fn number(&mut self, index: usize) -> Option<i32> {
        match self.take(index) {
            Value::Number(value) => Some(value),
            _ => None,
        }
    }

    /// A `/N` option, or `default` when it was not given.
    pub fn number_or(&mut self, index: usize, default: i32) -> i32 {
        self.number(index).unwrap_or(default)
    }

    /// A `/S` or `/T` option.
    pub fn switch(&mut self, index: usize) -> bool {
        matches!(self.take(index), Value::Switch(true))
    }

    /// A `/M` option; empty when none were given.
    pub fn strings(&mut self, index: usize) -> Vec<String> {
        match self.take(index) {
            Value::Strings(values) => values,
            _ => Vec::new(),
        }
    }

    /// A `/M/N` option; empty when none were given.
    pub fn numbers(&mut self, index: usize) -> Vec<i32> {
        match self.take(index) {
            Value::Numbers(values) => values,
            _ => Vec::new(),
        }
    }
}

/// A struct read from a command line by a `ReadArgs` template, one option
/// per field. Implement it with `#[derive(ReadArgs)]`.
///
/// From a Shell, [`ReadArgs::read_args`] reads the command line as any
/// Shell command does: `?` shows the template and reads the arguments from
/// the next line typed, and `?` typed there shows the help text. Workbench
/// gives a program no command line, so started from Workbench it parses an
/// empty one: a required option reports `required argument missing`.
pub trait ReadArgs: Sized {
    /// The template's options, in field order.
    #[doc(hidden)]
    fn arg_specs() -> &'static [ArgSpec];

    /// Extended help (`RDA_ExtHelp`), shown for a second `?`.
    #[doc(hidden)]
    fn arg_help() -> Option<&'static str>;

    /// Builds the struct from parsed values.
    #[doc(hidden)]
    fn from_arg_values(values: &mut ArgValues) -> Self;

    /// The template, such as `FILE/A/M,QUIET/S,SIZE/N/K,TO/K`.
    fn template() -> String {
        template(Self::arg_specs()).unwrap_or_default()
    }

    /// Parses the program's command line. Call it once: like `ReadArgs`
    /// in C, a second call reads the next line typed into the Shell.
    #[cfg(target_arch = "m68k")]
    fn read_args() -> Result<Self, ArgsError> {
        os::read_values(Self::arg_specs(), Self::arg_help(), None).map(|mut values| Self::from_arg_values(&mut values))
    }

    /// Parses `line` as a command line, such as an ARexx command's
    /// arguments. `?` in it is an ordinary argument. Characters outside
    /// ISO-8859-1 become `?`, and the line ends at a newline.
    #[cfg(target_arch = "m68k")]
    fn parse_args(line: &str) -> Result<Self, ArgsError> {
        os::read_values(Self::arg_specs(), None, Some(line)).map(|mut values| Self::from_arg_values(&mut values))
    }
}

/// Tool types such as `PUBSCREEN=Workbench` or `DONOTWAIT`, looked up as
/// `FindToolType` and `MatchToolValue` do: the name before `=` without
/// regard to case, the first entry that has it, and `|` between the
/// alternatives of a list.
#[derive(Clone, Copy, Debug)]
pub struct ToolTypeList<'a>(&'a [&'a str]);

impl<'a> ToolTypeList<'a> {
    /// Looks up names in `tool_types`.
    pub fn new(tool_types: &'a [&'a str]) -> Self {
        Self(tool_types)
    }

    /// The value of tool type `name`: the text after `=`, empty for an entry
    /// without one. `None` when there is no such tool type. As icon.library
    /// 47 (AmigaOS 3.2) does, spaces around the name and before the value do
    /// not count; version 37 (2.04) finds `X=1` but not `X = 1`.
    pub fn find(&self, name: &str) -> Option<&'a str> {
        self.0.iter().find_map(|entry| {
            let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
            key.trim_matches(' ').eq_ignore_ascii_case(name.trim_matches(' ')).then(|| value.trim_start_matches(' '))
        })
    }

    /// A string; `None` when the tool type is not there.
    pub fn string(&self, name: &str) -> Option<String> {
        self.find(name).map(String::from)
    }

    /// A string, or `default` when the tool type is not there.
    pub fn string_or(&self, name: &str, default: &str) -> String {
        self.find(name).unwrap_or(default).into()
    }

    /// A decimal number, as `ReadArgs` takes for `/N`: digits after an
    /// optional `-`, around them spaces. `None` when the tool type is not
    /// there; `ERROR_BAD_NUMBER` for another value.
    pub fn number(&self, name: &'static str) -> Result<Option<i32>, ArgsError> {
        self.find(name).map(|value| decimal(value).ok_or(ArgsError { code: ERROR_BAD_NUMBER, tool_type: Some(name) })).transpose()
    }

    /// A number, or `default` when the tool type is not there.
    pub fn number_or(&self, name: &'static str, default: i32) -> Result<i32, ArgsError> {
        Ok(self.number(name)?.unwrap_or(default))
    }

    /// A switch: on for the name alone and for `YES`, `ON`, `TRUE` or `1`,
    /// off for `NO`, `OFF`, `FALSE` or `0`, without regard to case. `None`
    /// when the tool type is not there; `ERROR_KEY_NEEDS_ARG`, as `ReadArgs`
    /// reports for a toggle, for another value.
    pub fn switch(&self, name: &'static str) -> Result<Option<bool>, ArgsError> {
        let Some(value) = self.find(name) else { return Ok(None) };
        let value = value.trim();
        let is = |words: &[&str]| words.iter().any(|word| value.eq_ignore_ascii_case(word));
        if value.is_empty() || is(&["YES", "ON", "TRUE", "1"]) {
            Ok(Some(true))
        } else if is(&["NO", "OFF", "FALSE", "0"]) {
            Ok(Some(false))
        } else {
            Err(ArgsError { code: ERROR_KEY_NEEDS_ARG, tool_type: Some(name) })
        }
    }

    /// A switch, or `default` when the tool type is not there.
    pub fn switch_or(&self, name: &'static str, default: bool) -> Result<bool, ArgsError> {
        Ok(self.switch(name)?.unwrap_or(default))
    }

    /// The alternatives of a list such as `ILBM|GIF`; empty when the tool
    /// type is not there or has no value.
    pub fn strings(&self, name: &str) -> Vec<String> {
        self.find(name).filter(|value| !value.is_empty()).map_or_else(Vec::new, |value| value.split('|').map(String::from).collect())
    }

    /// The numbers of a list such as `1|2|3`, each as for
    /// [`ToolTypeList::number`].
    pub fn numbers(&self, name: &'static str) -> Result<Vec<i32>, ArgsError> {
        self.strings(name).iter().map(|value| decimal(value).ok_or(ArgsError { code: ERROR_BAD_NUMBER, tool_type: Some(name) })).collect()
    }

    /// `value`, or `ERROR_REQUIRED_ARG_MISSING` for tool type `name`.
    pub fn require<T>(value: Option<T>, name: &'static str) -> Result<T, ArgsError> {
        value.ok_or(ArgsError { code: ERROR_REQUIRED_ARG_MISSING, tool_type: Some(name) })
    }
}

/// A decimal number as `ReadArgs` reads `/N`, with spaces around it.
fn decimal(value: &str) -> Option<i32> {
    let value = value.trim();
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// A struct read from icon tool types, one per field. Implement it with
/// `#[derive(ToolTypes)]`; the Workbench build writes the fields' defaults
/// into the program's icon.
pub trait ToolTypes: Sized {
    /// Reads the fields from `tool_types`, such as `["WIDTH=640",
    /// "DONOTWAIT"]`; a field whose tool type is not there takes its
    /// default.
    fn from_tool_types(tool_types: &[&str]) -> Result<Self, ArgsError>;

    /// The tool types the build writes into the icon, after a marker.
    #[doc(hidden)]
    fn icon_tool_types() -> &'static &'static str;

    /// The tool types the build writes into the program's icon: each
    /// field's default.
    fn default_tool_types() -> Vec<&'static str> {
        Self::icon_tool_types().split('\0').skip(1).take_while(|entry| !entry.is_empty()).collect()
    }

    /// Reads the program's own icon: from Workbench the icon that started
    /// it, from a Shell the `.info` file beside the program
    /// (`PROGDIR:name.info`). With no icon, or no `icon.library`, every
    /// field takes its default.
    #[cfg(target_arch = "m68k")]
    fn from_icon() -> Result<Self, ArgsError> {
        // Keeps the defaults in the linked program, where the build finds them.
        crate::retain_static(Self::icon_tool_types());
        let tool_types = os::program_tool_types();
        let tool_types: Vec<&str> = tool_types.iter().map(String::as_str).collect();
        Self::from_tool_types(&tool_types)
    }
}

/// Reads a struct that derives both: from a Shell its command line with
/// [`ReadArgs::read_args`], from Workbench its icon with
/// [`ToolTypes::from_icon`].
#[cfg(target_arch = "m68k")]
pub fn from_shell_or_icon<T: ReadArgs + ToolTypes>() -> Result<T, ArgsError> {
    if crate::started_from_workbench() { T::from_icon() } else { T::read_args() }
}

#[cfg(target_arch = "m68k")]
mod os {
    use super::{ArgKind, ArgSpec, ArgValues, ArgsError, Value, template};
    use alloc::{string::String, vec::Vec};
    use amiga_sys::{self as sys, types as t};
    use core::ffi::CStr;
    use core::ptr::null;

    const ERROR_NO_FREE_STORE: i32 = 103;
    const ERROR_BAD_TEMPLATE: i32 = 114;

    unsafe extern "C" {
        static __amiga_wb_message: u32;
    }

    /// Latin-1 bytes of `text`, `?` for other characters, then `end`.
    fn latin1(text: &str, end: &[u8]) -> Vec<u8> {
        text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).chain(end.iter().copied()).collect()
    }

    fn string(text: &CStr) -> String {
        text.to_bytes().iter().map(|&byte| char::from(byte)).collect()
    }

    fn error(code: i32) -> ArgsError {
        ArgsError { code, tool_type: None }
    }

    /// The `Fault` text for an error code, without a header or newline.
    pub(super) fn fault(code: i32) -> Option<String> {
        let dos = crate::Dos::startup().filter(|_| sys::in_process())?;
        let mut buffer = [0u8; 100];
        // SAFETY: the caller is a process, a NULL header is allowed, and the buffer is writable for its length.
        let length = unsafe { sys::Fault(dos.raw(), code, null(), buffer.as_mut_ptr(), buffer.len() as t::LONG) };
        let text = CStr::from_bytes_until_nul(&buffer[..length.clamp(0, 99) as usize + 1]).ok()?;
        let text = string(text);
        let text = text.trim_start_matches(": ").trim_end();
        (!text.is_empty()).then(|| text.into())
    }

    /// One option's slot, read by its kind; strings are copied out.
    ///
    /// # Safety
    /// `slot` is what `ReadArgs` put in the array for an option of `kind`,
    /// and the `RDArgs` it came from has not been freed.
    unsafe fn value(kind: ArgKind, slot: t::LONG) -> Value {
        let pointer = slot as u32 as usize;
        // Each NULL-terminated array of a /M option.
        let items = || {
            let mut next = pointer as *const u32;
            core::iter::from_fn(move || unsafe {
                let item = next.read();
                next = next.add(1);
                (item != 0).then_some(item as usize)
            })
        };
        // SAFETY: per the kind, a non-zero slot points to a string, a LONG, or a NULL-terminated array of either, all alive until FreeArgs.
        unsafe {
            match kind {
                ArgKind::Switch | ArgKind::Toggle(_) => Value::Switch(slot != 0),
                _ if pointer == 0 => Value::Absent,
                ArgKind::String => Value::String(string(CStr::from_ptr(pointer as *const _))),
                ArgKind::Number => Value::Number((pointer as *const t::LONG).read()),
                ArgKind::Strings => Value::Strings(items().map(|item| string(CStr::from_ptr(item as *const _))).collect()),
                ArgKind::Numbers => Value::Numbers(items().map(|item| (item as *const t::LONG).read()).collect()),
            }
        }
    }

    /// Runs `ReadArgs` for `specs` over `line`, or over the Shell command line.
    pub(super) fn read_values(specs: &[ArgSpec], help: Option<&str>, line: Option<&str>) -> Result<ArgValues, ArgsError> {
        let mut template = template(specs).ok_or(error(ERROR_BAD_TEMPLATE))?.into_bytes();
        template.push(0);
        // DOS answers only a process; a plain task has no reply port.
        let startup = crate::Dos::startup().filter(|_| sys::in_process()).ok_or(error(-1))?;
        let base = startup.raw();
        // SAFETY: the startup code keeps dos.library open until the program ends.
        let dos = unsafe { sys::Dos::from_raw(base) };
        // A toggle not given keeps its initial value, so that is its default.
        let mut array: Vec<t::LONG> = specs.iter().map(|spec| if spec.kind == ArgKind::Toggle(true) { -1 } else { 0 }).collect();
        // Workbench and other launchers give no command line in the input stream.
        // SAFETY: the caller is a process.
        let shell = line.is_none() && !crate::started_from_workbench() && unsafe { !sys::Cli(base).is_null() && !sys::Input(base).is_null() };
        let mut source = latin1(line.unwrap_or(""), b"\n");
        let help = help.map(|help| latin1(help, b"\0"));
        // The RDArgs and what ReadArgs attaches to it are given back however
        // the program ends, also while the values are copied out.
        let object = dos.AllocDosObject(sys::dos::DosObjectType::RdArgs).ok_or(error(ERROR_NO_FREE_STORE))?;
        let rdargs = object.as_raw().cast::<t::RDArgs>().as_ptr();
        // SAFETY: DOS allocated and cleared the RDArgs, which `object` owns;
        // the source, help, template and array outlive `parsed`, which frees
        // what ReadArgs attached, also after a failure; the array has a slot
        // per option.
        unsafe {
            if !shell {
                // A string source ends with a newline, and `?` in it is an argument.
                (*rdargs).RDA_Source.CS_Buffer = source.as_mut_ptr();
                (*rdargs).RDA_Source.CS_Length = source.len() as t::LONG;
                (*rdargs).RDA_Flags = t::RDAF_NOPROMPT as t::LONG;
            }
            if let Some(help) = &help {
                (*rdargs).RDA_ExtHelp = help.as_ptr().cast_mut();
            }
            let succeeded = !sys::ReadArgs(base, template.as_ptr(), array.as_mut_ptr(), rdargs).is_null();
            let failure = sys::IoErr(base);
            // With no memory to list them they are freed, and nothing is read.
            let parsed = sys::dos::Args::from_object(&object).map_err(|_| error(ERROR_NO_FREE_STORE))?;
            if !succeeded {
                return Err(error(failure));
            }
            let values = ArgValues(specs.iter().zip(&array).map(|(spec, &slot)| value(spec.kind, slot)).collect());
            drop(parsed);
            Ok(values)
        }
    }

    /// The tool types of the program's own icon; none when it has none, or
    /// when there is no `icon.library`: the user is not asked for a disk.
    pub(super) fn program_tool_types() -> Vec<String> {
        sys::dos::without_requesters(icon_tool_types)
    }

    fn icon_tool_types() -> Vec<String> {
        let (Ok(dos), Ok(icon)) = (sys::Dos::open(37), sys::Icon::open(37)) else { return Vec::new() };
        let object = if crate::started_from_workbench() {
            // SAFETY: the startup code keeps the WBStartup message until the program exits.
            let startup = unsafe { &*(__amiga_wb_message as usize as *const t::WBStartup) };
            if startup.sm_NumArgs < 1 || startup.sm_ArgList.is_null() {
                return Vec::new();
            }
            // SAFETY: the first argument is the program: a directory lock and a name in it.
            let tool = unsafe { startup.sm_ArgList.read() };
            if tool.wa_Lock.is_null() || tool.wa_Name.is_null() {
                return Vec::new();
            }
            // SAFETY: Workbench keeps the lock and name until the reply; the lock is only borrowed.
            let (lock, name) = unsafe { (sys::dos::Lock::borrowed(&dos, tool.wa_Lock), CStr::from_ptr(tool.wa_Name.cast())) };
            dos.CurrentDir(&lock, || icon.GetDiskObject(name)).ok().flatten()
        } else {
            let mut program = [0u8; 256];
            let Ok(name) = dos.GetProgramName(&mut program) else { return Vec::new() };
            let name = dos.FilePart(name).to_bytes();
            if name.is_empty() {
                return Vec::new();
            }
            let mut path = b"PROGDIR:".to_vec();
            path.extend_from_slice(name);
            path.push(0);
            CStr::from_bytes_with_nul(&path).ok().and_then(|path| icon.GetDiskObject(path))
        };
        object.map_or_else(Vec::new, |object| object.do_ToolTypes().map(string).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_names_round_trip_without_substitution() {
        let args = parse_command_line(b"\"RAM:caf\xe9 prix.c\"");
        assert_eq!(latin1_cstring(&args[0]).unwrap().as_bytes(), b"RAM:caf\xe9 prix.c");
        assert!(latin1_cstring("price \u{20ac}").is_none());
        assert!(latin1_cstring("a\0b").is_none());
        assert_eq!(latin1_cstring("").unwrap().as_bytes(), b"");
    }

    #[test]
    fn amiga_quoting_and_latin1() {
        assert_eq!(
            parse_command_line(b"show uaehf.device 1"),
            ["show", "uaehf.device", "1"]
        );
        assert_eq!(
            parse_command_line(b"fsadd \"RAM:my*\"fs* n\xE9\" PFS3"),
            ["fsadd", "RAM:my\"fs n\u{e9}", "PFS3"]
        );
        assert_eq!(parse_command_line(b" \t\"\"  "), [""]);
        assert_eq!(parse_command_bytes(b"CHECK \"SYS:Pr\xE9sets\""), [b"CHECK".to_vec(), b"SYS:Pr\xE9sets".to_vec()]);
    }

    #[test]
    fn quoted_argv_round_trips_and_rejects_shell_expansion() {
        let parts = [c"C:Copy Icon", c"RAM:star*and*\"quote", c"SYS:plain"];
        let command = quote_shell_argv(&parts).unwrap();
        assert_eq!(parse_command_bytes(&command), parts.map(|part| part.to_bytes().to_vec()));
        assert!(quote_shell_argv(&[c"C:tool", c"RAM:$secret"]).is_none());
        assert!(quote_shell_argv(&[c"C:tool", c"RAM:`execute`"]).is_none());
        assert!(quote_shell_argv(&[c"C:tool", c"line\nnext"]).is_none());
    }

    const fn spec(name: &'static str, kind: ArgKind) -> ArgSpec {
        ArgSpec { name, aliases: &[], kind, required: false, keyword: false, rest: false }
    }

    #[test]
    fn templates_carry_every_modifier() {
        let specs = [
            ArgSpec { required: true, ..spec("FILE", ArgKind::Strings) },
            spec("QUIET", ArgKind::Switch),
            ArgSpec { aliases: &["S"], keyword: true, ..spec("SIZE", ArgKind::Number) },
            ArgSpec { keyword: true, ..spec("TO", ArgKind::String) },
            spec("FLAG", ArgKind::Toggle(true)),
            ArgSpec { rest: true, ..spec("REST", ArgKind::String) },
        ];
        assert_eq!(template(&specs).as_deref(), Some("FILE/A/M,QUIET/S,S=SIZE/N/K,TO/K,FLAG/T,REST/F"));
        assert_eq!(template(&[spec("N", ArgKind::Numbers), ArgSpec { required: true, ..spec("A", ArgKind::Number) }]).as_deref(), Some("N/M/N,A/A/N"));
    }

    #[test]
    fn templates_reject_what_readargs_cannot_take() {
        assert_eq!(template(&[]), None);
        assert_eq!(template(&[spec("A", ArgKind::Strings), spec("B", ArgKind::Numbers)]), None);
        for name in ["", "A,B", "A/S", "A=B", "A B", "A\"", "\u{e9}"] {
            assert_eq!(template(&[spec(name, ArgKind::String)]), None, "{name:?}");
        }
        assert_eq!(template(&[ArgSpec { aliases: &["X,Y"], ..spec("A", ArgKind::String) }]), None);
        assert_eq!(template(&[ArgSpec { required: true, ..spec("S", ArgKind::Switch) }]), None);
        assert_eq!(template(&[ArgSpec { keyword: true, ..spec("T", ArgKind::Toggle(false)) }]), None);
        assert_eq!(template(&[ArgSpec { rest: true, ..spec("N", ArgKind::Number) }]), None);
        assert_eq!(template(&[ArgSpec { rest: true, keyword: true, ..spec("R", ArgKind::String) }]), None);
        let many: Vec<ArgSpec> = (0..=MAX_OPTIONS).map(|_| spec("A", ArgKind::String)).collect();
        assert_eq!(template(&many), None);
        assert!(template(&many[1..]).is_some());
    }

    #[test]
    fn values_are_taken_once_and_by_kind() {
        let mut values = ArgValues(Vec::from([Value::String("x".into()), Value::Number(5), Value::Switch(true), Value::Strings(Vec::from(["a".into()])), Value::Numbers(Vec::from([1, 2])), Value::Absent]));
        assert_eq!(values.number(0), None, "a string is not a number");
        assert_eq!(values.string_or(0, "d"), "d", "taken already");
        assert_eq!(values.number_or(1, 9), 5);
        assert!(values.switch(2));
        assert!(!values.switch(2));
        assert_eq!(values.strings(3), ["a"]);
        assert_eq!(values.numbers(4), [1, 2]);
        assert_eq!(values.string(5), None);
        assert_eq!(values.string_or(99, "d"), "d");
    }

    #[test]
    fn tool_types_match_names_as_find_tool_type_does() {
        // What icon.library 47.x returned for these entries on AmigaOS 3.2.
        let entries = ["(WIDTH=1)", "width=640", "WIDTH=2", "DONOTWAIT", "PubScreen=My Screen", "X =1", " Y=2", "Z= 3", "V\t=5", "U = 6 ", "EMPTY="];
        let list = ToolTypeList::new(&entries);
        assert_eq!(list.find("WIDTH"), Some("640"));
        assert_eq!(list.find("donotwait"), Some(""));
        assert_eq!(list.string("PUBSCREEN").as_deref(), Some("My Screen"));
        assert_eq!([list.find("X"), list.find("Y"), list.find("Z"), list.find("U")], [Some("1"), Some("2"), Some("3"), Some("6 ")]);
        assert_eq!(list.find("V"), None, "only spaces are trimmed");
        assert_eq!(list.find("WID"), None);
        assert_eq!(list.string_or("EMPTY", "d"), "");
        assert_eq!(list.string_or("MISSING", "d"), "d");
    }

    #[test]
    fn tool_type_numbers_read_as_readargs_does() {
        let entries = ["A=640", "B= -12 ", "C=+1", "D=0x10", "E=99999999999", "F=", "G=1|2|3", "H=1|x"];
        let list = ToolTypeList::new(&entries);
        assert_eq!(list.number("A"), Ok(Some(640)));
        assert_eq!(list.number("B"), Ok(Some(-12)));
        for name in ["C", "D", "E", "F"] {
            let error = list.number(name).unwrap_err();
            assert_eq!((error.code(), error.tool_type()), (115, Some(name)));
        }
        assert_eq!(list.number_or("Z", 7), Ok(7));
        assert_eq!(list.numbers("G"), Ok(Vec::from([1, 2, 3])));
        assert_eq!(list.numbers("H").unwrap_err().code(), 115);
        assert_eq!(list.numbers("Z"), Ok(Vec::new()));
    }

    #[test]
    fn tool_type_switches_and_lists() {
        let entries = ["A", "B=yes", "C=Off", "D=0", "E=maybe", "L=ILBM|GIF", "M="];
        let list = ToolTypeList::new(&entries);
        assert_eq!(list.switch("A"), Ok(Some(true)));
        assert_eq!(list.switch("B"), Ok(Some(true)));
        assert_eq!(list.switch("C"), Ok(Some(false)));
        assert_eq!(list.switch("D"), Ok(Some(false)));
        assert_eq!(list.switch("E"), Err(ArgsError { code: 117, tool_type: Some("E") }));
        assert_eq!(list.switch_or("Z", true), Ok(true));
        assert_eq!(list.strings("L"), ["ILBM", "GIF"]);
        assert!(list.strings("M").is_empty());
        assert!(list.strings("Z").is_empty());
        assert_eq!(ToolTypeList::require(list.string("Z"), "Z"), Err(ArgsError { code: 116, tool_type: Some("Z") }));
        assert_eq!(ToolTypeList::require(Some(1), "Z"), Ok(1));
    }

    #[test]
    fn errors_name_the_tool_type() {
        let error = ArgsError { code: 115, tool_type: Some("WIDTH") };
        assert_eq!(alloc::format!("{error}"), "WIDTH: AmigaDOS error 115");
        assert_eq!(alloc::format!("{}", ArgsError { code: 116, tool_type: None }), "AmigaDOS error 116");
    }
}
