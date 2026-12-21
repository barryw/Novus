//! Generates the `amiga-sys` raw bindings from a developer's local Amiga NDK.
//! Generated code is written only to Cargo's build directory.
//!
//! SFD files supply library vectors and registers. The C headers supply types
//! and constants through bindgen. Every generated vector is checked against the
//! NDK's independent FD files, and generation fails on any disagreement.

mod supplemental;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

type Res<T> = Result<T, Box<dyn Error>>;
type Autodocs = HashMap<String, Vec<(String, String)>>;

#[derive(Debug)]
struct CleanComments;

impl bindgen::callbacks::ParseCallbacks for CleanComments {
    fn process_comment(&self, comment: &str) -> Option<String> {
        let text = comment.lines()
            .map(|line| line.trim().trim_matches('*').trim())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then(|| doc_sentence(&text))
    }
}

fn index_autodocs(source: &str, docs: &mut Autodocs) {
    for page in source.split('\x0c').skip(1) {
        let Some(heading) = page.lines().next().and_then(|line| line.split_whitespace().next()) else { continue };
        let Some((owner, name)) = heading.split_once('/') else { continue };
        if name.starts_with('-') { continue; }
        let body = page.trim();
        if !body.is_empty() {
            docs.entry(name.to_string()).or_default().push((owner.to_string(), body.to_string()));
        }
    }
}

fn plain_amigaguide(line: &str) -> String {
    let mut output = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("@{") {
        output.push_str(&rest[..start]);
        let Some(end) = rest[start + 2..].find('}') else { break };
        let markup = &rest[start + 2..start + 2 + end];
        if let Some(label) = markup.strip_prefix('"').and_then(|text| text.split_once('"')) {
            output.push_str(label.0);
        }
        rest = &rest[start + 3 + end..];
    }
    output.push_str(rest);
    output
}

fn index_amigaguide(source: &str, docs: &mut Autodocs) {
    let mut page: Option<(String, String, Vec<String>)> = None;
    for line in source.lines() {
        if line.starts_with("@Node ") {
            let mut fields = line.split('"');
            let _ = fields.next();
            let name = fields.next().and_then(|name| name.strip_suffix("()"));
            let _ = fields.next();
            let owner = fields.next().and_then(|title| title.split_once('/').map(|(owner, _)| owner));
            page = name.zip(owner).map(|(name, owner)| (name.to_string(), owner.to_string(), Vec::new()));
        } else if line.starts_with("@EndNode") {
            if let Some((name, owner, body)) = page.take() {
                docs.entry(name.clone()).or_default().push((owner.clone(), format!("{owner}/{name}\n{}", body.join("\n"))));
            }
        } else if let Some((_, _, body)) = &mut page {
            body.push(plain_amigaguide(line));
        }
    }
}

fn index_c_autodocs(source: &str, docs: &mut Autodocs) {
    let mut page: Option<(String, String, Vec<String>)> = None;
    for line in source.lines() {
        if let Some(heading) = line.strip_prefix("/****** ") {
            let name = heading.split_whitespace().next().and_then(|name| name.split_once('/'));
            page = name.map(|(owner, name)| (name.to_string(), owner.to_string(), Vec::new()));
        } else if line.trim() == "*/" {
            if let Some((name, owner, body)) = page.take() {
                docs.entry(name.clone()).or_default().push((owner.clone(), format!("{owner}/{name}\n{}", body.join("\n"))));
            }
        } else if let Some((_, _, body)) = &mut page {
            body.push(line.trim_start().trim_start_matches('*').trim_start().to_string());
        }
    }
}

fn read_autodocs(ndk: &Path) -> Res<Autodocs> {
    let directory = ndk.join("Autodocs");
    if !directory.is_dir() { return Ok(HashMap::new()); }
    let mut paths = fs::read_dir(&directory)?.map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    let mut docs = HashMap::new();
    for path in paths {
        if path.extension().is_some_and(|ext| ext == "doc") {
            let source = fs::read(&path)?;
            index_autodocs(&String::from_utf8_lossy(&source), &mut docs);
        }
    }
    let guide_dir = directory.join("AG");
    if guide_dir.is_dir() {
        let mut paths = fs::read_dir(guide_dir)?.map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()?;
        paths.sort();
        for path in paths {
            if path.is_file() {
                let source = fs::read(&path)?;
                index_amigaguide(&String::from_utf8_lossy(&source), &mut docs);
            }
        }
    }
    let trackfile = ndk.join("DAControl+trackfile/trackfile/functions.c");
    if trackfile.is_file() {
        let source = fs::read(&trackfile)?;
        index_c_autodocs(&String::from_utf8_lossy(&source), &mut docs);
    }
    Ok(docs)
}

fn autodoc<'a>(docs: &'a Autodocs, module: &str, name: &str) -> Option<&'a str> {
    let lookup_name = match (module, name) {
        ("debug" | "ddebug", "cmpstrexec") => "KCmpStr",
        ("debug", "kgetc" | "kgetchar" | "kgetch" | "KGetCh") => "KGetChar",
        ("debug", "kgetnum") => "KGetNum",
        ("debug", "KMayGetCh") => "KMayGetChar",
        ("debug", "KPutFmt" | "kprintf") => "KPrintF",
        ("debug", "kputc" | "kputchar" | "kputch" | "KPutCh") => "KPutChar",
        ("debug", "kputs" | "KPutS") => "KPutStr",
        ("ddebug", "dgetnum") => "DGetNum",
        ("ddebug", "dputchar" | "dputch" | "DPutCh" | "dputc") => "DPutChar",
        ("ddebug", "dputstr" | "dputs" | "DPutS") => "DPutStr",
        ("ddebug", "dgetchar" | "dgetch" | "DGetCh" | "dgetc") => "DGetChar",
        ("ddebug", "DMayGetCh") => "DMayGetChar",
        ("ddebug", "dprintf" | "DPrintF") => "DPutFmt",
        ("graphics", "GfxLookUp") => "GfxLookUP",
        ("graphics", "SetRPAttrsA" | "SetRPAttrs") => "SetRPAttrA",
        ("graphics", "GetRPAttrsA" | "GetRPAttrs") => "GetRPAttrA",
        ("listbrowser", "SetLBColumnInfoAttrsA" | "SetLBColumnInfoAttrs") => "SetColumnInfoAttrsA",
        ("listbrowser", "GetLBColumnInfoAttrsA" | "GetLBColumnInfoAttrs") => "GetColumnInfoAttrsA",
        ("locale", name) if matches!(name, "IsAlNum" | "IsAlpha" | "IsCntrl" | "IsDigit" |
            "IsGraph" | "IsLower" | "IsPrint" | "IsPunct" | "IsSpace" | "IsUpper" | "IsXDigit") => "IsXXXX",
        _ => name,
    };
    let entries = docs.get(lookup_name)?;
    let owner = match (module, name) {
        ("alib", _) => "amiga",
        ("cardres", _) => "card",
        ("wb", _) => "workbench",
        ("layout", name) if name.starts_with("PAGE_") || name.contains("PageGadget") => "page",
        ("virtual_", _) => "virtual",
        _ => module,
    };
    entries.iter().find(|(source, _)| source.split(['.', '_']).next() == Some(owner))
        .map(|(_, body)| body.as_str())
}

fn function_autodoc<'a>(docs: &'a Autodocs, library: &Library, function: &Function) -> Option<&'a str> {
    autodoc(docs, &library.module, &function.name).or_else(|| {
        library.functions.iter()
            .filter(|other| other.lvo == function.lvo && other.name != function.name)
            .find_map(|other| autodoc(docs, &library.module, &other.name))
    })
}

fn autodoc_summary(text: &str, name: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|line| line.trim() != "NAME").skip(1);
    let line = lines.find(|line| !line.trim().is_empty())?.trim();
    let description = line.split_once("--").or_else(|| line.split_once(" - ")).map(|(_, description)| description)
        .or_else(|| line.strip_prefix(name))?
        .trim_start().trim_start_matches(['-', '—']).trim();
    (!description.is_empty()).then(|| description.to_string())
}

fn emit_autodoc(output: &mut String, text: &str) -> Res<()> {
    writeln!(output, "///\n/// NDK Autodoc:\n/// ```text")?;
    for line in text.lines() { writeln!(output, "/// {line}")?; }
    writeln!(output, "/// ```")?;
    Ok(())
}

const SCRATCH: [&str; 4] = ["d0", "d1", "a0", "a1"];
const RUST_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "union", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

#[derive(Debug)]
struct Param {
    name: String,
    ctype: String,
    is_function_pointer: bool,
    is_varargs_words: bool,
    regs: Vec<String>,
}

#[derive(Debug)]
struct Function {
    name: String,
    ret: String,
    params: Vec<Param>,
    lvo: i32,
    version: u32,
    is_alias: bool,
    is_varargs: bool,
}

#[derive(Debug)]
struct Library {
    module: String,
    file: String,
    libname: Option<String>,
    base: Option<String>,
    includes: Vec<String>,
    functions: Vec<Function>,
}

#[derive(PartialEq)]
enum Next {
    Normal,
    Alias,
    Varargs,
}

/// Splits `head(args)(regs)`. Returns None while the declaration is incomplete.
fn split_declaration(text: &str) -> Res<Option<(String, String, String)>> {
    fn group(text: &str, open: usize) -> Option<usize> {
        let mut depth = 0;
        for (offset, ch) in text[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(open + offset);
                    }
                }
                _ => {}
            }
        }
        None
    }

    let Some(args_open) = text.find('(') else { return Ok(None) };
    let Some(args_close) = group(text, args_open) else { return Ok(None) };
    let rest = &text[args_close + 1..];
    let trimmed = rest.trim_start();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !trimmed.starts_with('(') {
        return Err(format!("malformed declaration: {text}").into());
    }
    let regs_open = args_close + 1 + (rest.len() - trimmed.len());
    let Some(regs_close) = group(text, regs_open) else { return Ok(None) };
    Ok(Some((
        text[..args_open].trim().to_string(),
        text[args_open + 1..args_close].trim().to_string(),
        text[regs_open + 1..regs_close].trim().to_string(),
    )))
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn identifier_suffix(text: &str) -> &str {
    let start = text
        .rfind(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .map_or(0, |index| index + 1);
    &text[start..]
}

fn safe_name(name: &str, index: usize, used: &mut HashSet<String>) -> String {
    let mut candidate = if name.is_empty() { format!("arg{index}") } else { name.to_string() };
    if RUST_KEYWORDS.contains(&candidate.as_str()) || candidate == "_" {
        candidate.push('_');
    }
    while !used.insert(candidate.clone()) {
        candidate.push('_');
    }
    candidate
}

fn parse_param(text: &str, index: usize, used: &mut HashSet<String>) -> (String, String, bool) {
    if let Some(start) = text.find("(*") {
        let tail = &text[start + 2..];
        let end = tail.find(')').unwrap_or(tail.len());
        return (safe_name(tail[..end].trim(), index, used), String::new(), true);
    }

    let mut text = text.trim().to_string();
    let mut array_stars = 0;
    while text.ends_with(']') {
        let Some(open) = text.rfind('[') else { break };
        text.truncate(open);
        text = text.trim_end().to_string();
        array_stars += 1;
    }

    let last = identifier_suffix(&text).to_string();
    let before = text[..text.len() - last.len()].trim();
    let unnamed = before.is_empty()
        || matches!(before, "struct" | "union" | "CONST" | "const" | "unsigned" | "CONST struct");
    let (name, ctype) = if unnamed { (String::new(), text.clone()) } else { (last, before.to_string()) };
    (safe_name(&name, index, used), format!("{ctype}{}", "*".repeat(array_stars)), false)
}

fn parse_registers(text: &str) -> Vec<Vec<String>> {
    text.split(',')
        .map(str::trim)
        .filter(|reg| !reg.is_empty())
        .map(|reg| reg.split(['-', '/']).map(|part| part.trim().to_ascii_lowercase()).collect())
        .collect()
}

fn parse_sfd(path: &Path) -> Res<Library> {
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    let stem = file.strip_suffix("_lib.sfd").ok_or("unexpected SFD filename")?;
    let mut module: String =
        stem.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch.to_ascii_lowercase() } else { '_' }).collect();
    if RUST_KEYWORDS.contains(&module.as_str()) {
        module.push('_');
    }

    let mut library = Library {
        module,
        file: file.clone(),
        libname: None,
        base: None,
        includes: Vec::new(),
        functions: Vec::new(),
    };
    let text = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    let (mut bias, mut version, mut private, mut next) = (0i32, 0u32, false, Next::Normal);
    let mut pending = String::new();

    for raw in text.lines() {
        let line = raw.trim();
        // Some SFDs mark the vectors of a later version only in a comment:
        // "*--- functions in V45 or higher ---".
        if let Some(later) = line.strip_prefix('*').and_then(|comment| comment.split_once(" in V"))
            .filter(|(before, after)| before.contains("function") && after.contains("or higher"))
            .and_then(|(_, after)| after.split_whitespace().next()?.parse::<u32>().ok()) {
            version = version.max(later);
        }
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        if pending.is_empty() {
            if let Some(directive) = line.strip_prefix("==") {
                let (word, value) = directive.split_once(char::is_whitespace).unwrap_or((directive, ""));
                let value = value.trim();
                match word {
                    "basetype" => library.base = Some(value.to_string()),
                    "libname" => library.libname = Some(value.to_string()),
                    "include" => library.includes.push(value.trim_matches(['<', '>']).to_string()),
                    "bias" => bias = value.parse()?,
                    "reserve" => bias += 6 * value.parse::<i32>()?,
                    "version" => version = value.parse()?,
                    "private" => private = true,
                    "public" => private = false,
                    "alias" => next = Next::Alias,
                    "varargs" => next = Next::Varargs,
                    "id" | "base" | "end" | "copyright" => {}
                    other => return Err(format!("{file}: unknown directive =={other}").into()),
                }
                continue;
            }
        }

        pending.push(' ');
        pending.push_str(line);
        let Some((head, args, regs)) = split_declaration(pending.trim())? else { continue };
        pending.clear();

        let lvo = if next == Next::Normal {
            let current = bias;
            bias += 6;
            current
        } else {
            bias - 6
        };
        let kind = std::mem::replace(&mut next, Next::Normal);
        let name = identifier_suffix(&head).to_string();
        let ret = head[..head.len() - name.len()].trim().to_string();
        if name.is_empty() || ret.is_empty() {
            return Err(format!("{file}: cannot parse declaration head '{head}'").into());
        }
        // graphics.doc/OpenFont marks these public-SFD vectors system-private since V39.
        if private || (library.module == "graphics" && matches!(name.as_str(), "WeighTAMatch" | "WeighTAMatchTags")) {
            continue;
        }

        let mut arg_list = if matches!(args.as_str(), "" | "VOID" | "void") {
            Vec::new()
        } else {
            split_top_level(&args)
        };
        let mut registers = parse_registers(&regs);
        let is_varargs = kind == Next::Varargs;
        if is_varargs {
            if arg_list.pop().as_deref() != Some("...") {
                return Err(format!("{file}: {name} has ==varargs without trailing ...").into());
            }
        } else if args.contains("...") {
            return Err(format!("{file}: {name} has unsupported variadic vector without ==varargs").into());
        }
        let words_reg = if is_varargs {
            if registers.len() == arg_list.len() {
                arg_list.pop();
            } else if registers.len() != arg_list.len() + 1 {
                return Err(format!("{file}: {name} has unsupported variadic registers {registers:?}").into());
            }
            let reg = registers.pop().ok_or_else(|| format!("{file}: {name} has no variadic register"))?;
            if reg.len() != 1 {
                return Err(format!("{file}: {name} has unsupported variadic register {reg:?}").into());
            }
            Some(reg)
        } else {
            None
        };
        if arg_list.len() != registers.len() {
            return Err(format!("{file}: {name} has {} args, {} registers", arg_list.len(), registers.len()).into());
        }

        let mut used = HashSet::from(["__base".to_string()]);
        let params = arg_list
            .iter()
            .zip(registers)
            .enumerate()
            .map(|(index, (arg, regs))| {
                let (name, ctype, is_function_pointer) = parse_param(arg, index, &mut used);
                Param { name, ctype, is_function_pointer, is_varargs_words: false, regs }
            })
            .collect::<Vec<_>>();
        let mut params = params;
        if let Some(regs) = words_reg {
            let mut used = params.iter().map(|param| param.name.clone()).collect();
            params.push(Param {
                name: safe_name("words", params.len(), &mut used),
                ctype: String::new(),
                is_function_pointer: false,
                is_varargs_words: true,
                regs,
            });
        }
        library.functions.push(Function { name, ret, params, lvo, version, is_alias: kind == Next::Alias, is_varargs });
    }
    if !pending.trim().is_empty() {
        return Err(format!("{file}: unterminated declaration: {pending}").into());
    }
    Ok(library)
}

/// Returns named vectors verified and aliases verified against an FD vector's LVO.
fn verify_against_fd(library: &Library, fd_path: &Path) -> Res<(usize, Vec<String>)> {
    let text = String::from_utf8_lossy(&fs::read(fd_path)?).into_owned();
    let mut bias = 0;
    let mut vectors: HashMap<String, (i32, Vec<String>)> = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        if let Some(value) = line.strip_prefix("##bias") {
            bias = value.trim().parse()?;
        } else if !line.starts_with("##") {
            let open = line.find('(').ok_or_else(|| format!("{}: bad FD line {line}", library.file))?;
            let name = line[..open].trim().to_string();
            let regs_open = line.rfind('(').unwrap();
            let regs = line[regs_open + 1..]
                .trim_end_matches(')')
                .split([',', '/', '-'])
                .map(|reg| reg.trim().to_ascii_lowercase())
                .filter(|reg| !reg.is_empty())
                .collect();
            vectors.insert(name, (bias, regs));
            bias += 6;
        }
    }

    let mut verified = 0;
    let mut aliases = Vec::new();
    for function in &library.functions {
        let Some((offset, regs)) = vectors.get(&function.name) else {
            let ours: Vec<String> = function.params.iter().flat_map(|param| param.regs.clone()).collect();
            if (function.is_alias || function.is_varargs) && vectors.values().any(|(offset, regs)| {
                *offset == function.lvo
                    && if function.is_varargs { ours == *regs } else { ours.iter().all(|reg| regs.contains(reg)) }
            }) {
                aliases.push(function.name.clone());
                continue;
            }
            return Err(format!("{}: {} has no matching FD vector", library.file, function.name).into());
        };
        if *offset != function.lvo {
            return Err(format!("{}: {} SFD -{} vs FD -{offset}", library.file, function.name, function.lvo).into());
        }
        let ours: Vec<String> = function.params.iter().flat_map(|param| param.regs.clone()).collect();
        if &ours != regs {
            return Err(format!("{}: {} registers {ours:?} vs FD {regs:?}", library.file, function.name).into());
        }
        verified += 1;
    }
    Ok((verified, aliases))
}

/// Collects every type header. Prototype directories are excluded because the
/// function bindings come from SFD files.
fn collect_headers(root: &Path, directory: &Path, headers: &mut BTreeSet<String>) -> Res<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            if !matches!(name.as_ref(), "clib" | "inline" | "pragma" | "pragmas" | "proto" | "ppcinline") {
                collect_headers(root, &path, headers)?;
            }
        } else if name.ends_with(".h") {
            headers.insert(path.strip_prefix(root)?.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

#[derive(Default)]
struct HeaderDocs {
    items: HashMap<String, HeaderItem>,
    fields: HashMap<(String, String), String>,
}

struct HeaderItem {
    header: String,
    declaration: String,
    comment: String,
    alternatives: Vec<(String, String)>,
}

fn identifier(text: &str) -> &str {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).next().unwrap_or("")
}

fn c_comment(lines: &[&str], start: usize, inline: bool) -> String {
    let Some(mut line) = lines.get(start).copied() else { return String::new(); };
    if inline {
        let Some((_, rest)) = line.split_once("/*") else { return String::new(); };
        line = rest;
    } else {
        let Some(rest) = line.trim_start().strip_prefix("/*") else { return String::new(); };
        line = rest;
    }
    let mut parts = Vec::new();
    for index in start..lines.len() {
        let current = if index == start { line } else { lines[index] };
        let (text, done) = current.split_once("*/").map_or((current, false), |(text, _)| (text, true));
        let text = text.trim().trim_start_matches('*').trim();
        if !text.is_empty() { parts.push(text); }
        if done { break; }
    }
    parts.join(" ")
}

fn comment_after(lines: &[&str], index: usize) -> String {
    if lines[index].contains("/*") { return c_comment(lines, index, true); }
    let next = index + 1;
    if lines.get(next).is_some_and(|line| line.trim_start().starts_with("/*")) {
        return c_comment(lines, next, false);
    }
    String::new()
}

fn is_definition(lines: &[&str], index: usize, rest: &str) -> bool {
    let name = identifier(rest);
    if name.is_empty() { return false; }
    let after = rest[name.len()..].split("/*").next().unwrap_or("").trim_start();
    if after.starts_with('{') { return true; }
    if !after.is_empty() { return false; }
    lines[index + 1..].iter().find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim_start().starts_with('{'))
}

fn c_definition(lines: &[&str], start: usize) -> String {
    let mut declaration = String::new();
    let mut depth = 0i32;
    let mut opened = false;
    for line in &lines[start..] {
        if !declaration.is_empty() { declaration.push('\n'); }
        declaration.push_str(line.trim_end());
        for byte in line.bytes() {
            if byte == b'{' { depth += 1; opened = true; }
            if byte == b'}' { depth -= 1; }
        }
        if opened && depth == 0 { break; }
    }
    declaration
}

fn index_header(header: &str, source: &str, docs: &mut HeaderDocs) {
    let lines: Vec<&str> = source.lines().collect();
    let mut owner = None::<String>;
    let mut section = None::<String>;
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim_start();
        if raw.starts_with("/*") {
            let comment = c_comment(&lines, index, false);
            if comment.len() <= 100 && comment.chars().any(char::is_alphabetic)
                && !comment.contains("$VER") && !comment.contains("Copyright") {
                section = Some(comment);
            }
        }
        if line.starts_with("};") { owner = None; }
        if let Some(rest) = line.strip_prefix("#define").map(str::trim_start) {
            let name = identifier(rest);
            if !name.is_empty() && !rest[name.len()..].starts_with('(') {
                let declaration = line.split("/*").next().unwrap_or(line).trim().to_string();
                let comment = match comment_after(&lines, index) {
                    comment if !comment.is_empty() => comment,
                    _ => section.clone().unwrap_or_default(),
                };
                let item = HeaderItem { header: header.into(), declaration, comment, alternatives: Vec::new() };
                docs.items.entry(name.into()).and_modify(|old| {
                    if old.declaration != item.declaration {
                        old.alternatives.push((item.header.clone(), item.declaration.clone()));
                    } else if old.comment.is_empty() && !item.comment.is_empty() {
                        old.comment = item.comment.clone();
                    }
                }).or_insert(item);
            }
        }
        if line.starts_with("typedef ") && line.contains(';') && !line.contains('(') && !line.contains('{') {
            let declaration = line.split("/*").next().unwrap_or(line).trim();
            let before_end = declaration.split(';').next().unwrap_or("").split('[').next().unwrap_or("");
            let name = before_end.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .filter(|word| !word.is_empty()).last().unwrap_or("");
            if !name.is_empty() {
                docs.items.entry(name.into()).or_insert_with(|| HeaderItem {
                    header: header.into(), declaration: declaration.into(), comment: comment_after(&lines, index), alternatives: Vec::new(),
                });
            }
        }
        for prefix in ["struct ", "union "] {
            if let Some(rest) = line.strip_prefix(prefix) {
                if is_definition(&lines, index, rest) {
                    let name = identifier(rest);
                    let definition = HeaderItem {
                        header: header.into(), declaration: c_definition(&lines, index), comment: String::new(), alternatives: Vec::new(),
                    };
                    docs.items.entry(name.into()).and_modify(|old| {
                        if old.declaration.starts_with("typedef ") { *old = HeaderItem {
                            header: definition.header.clone(), declaration: definition.declaration.clone(), comment: definition.comment.clone(), alternatives: Vec::new(),
                        }; }
                    }).or_insert(definition);
                    owner = Some(name.into());
                }
            }
        }
        if let Some(name) = &owner {
            if let Some((declaration, _)) = line.split_once(';') {
                let field = declaration.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                    .filter(|word| !word.is_empty()).last().unwrap_or("");
                let comment = comment_after(&lines, index);
                if !field.is_empty() && !comment.is_empty() {
                    docs.fields.entry((name.clone(), field.into())).or_insert(comment);
                }
            }
        }
    }
}

fn header_docs(include: &Path, headers: &BTreeSet<String>) -> Res<HeaderDocs> {
    let mut docs = HeaderDocs::default();
    for header in headers {
        let source = fs::read(include.join(header))?;
        index_header(header, &String::from_utf8_lossy(&source), &mut docs);
    }
    Ok(docs)
}

fn doc_sentence(text: &str) -> String {
    text.replace('[', "\\[").replace(']', "\\]").replace('`', "'")
}

fn annotate_types(bindings: &str, docs: &HeaderDocs) -> String {
    let mut output = String::with_capacity(bindings.len() + bindings.len() / 3);
    let mut owner = None::<String>;
    for line in bindings.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('}') { owner = None; }
        if let Some(item) = trimmed.strip_prefix("pub ") {
            let indent = &line[..line.len() - trimmed.len()];
            let (kind, rest) = if let Some(rest) = item.strip_prefix("unsafe fn ") {
                ("unsafe function", rest)
            } else if let Some(rest) = item.strip_prefix("const fn ") {
                ("function", rest)
            } else if let Some(rest) = item.strip_prefix("fn ") {
                ("function", rest)
            } else if let Some(rest) = item.strip_prefix("const ") {
                ("constant", rest)
            } else if let Some(rest) = item.strip_prefix("type ") {
                ("type alias", rest)
            } else if let Some(rest) = item.strip_prefix("struct ") {
                ("structure", rest)
            } else if let Some(rest) = item.strip_prefix("union ") {
                ("union", rest)
            } else {
                ("field", item)
            };
            let name = identifier(rest);
            if !name.is_empty() {
                if kind == "structure" || kind == "union" { owner = Some(name.into()); }
                let field_comment = owner.as_ref().and_then(|owner| docs.fields.get(&(owner.clone(), name.into())));
                let source = docs.items.get(name);
                let project = source.or_else(|| owner.as_ref().and_then(|owner| docs.items.get(owner)))
                    .is_some_and(|item| item.header.starts_with("project/"));
                let origin = if project { "Miggy1200" } else { "NDK" };
                let comment = field_comment.map(String::as_str).or_else(|| source.filter(|item| item.alternatives.is_empty()).map(|item| item.comment.as_str()))
                    .filter(|comment| !comment.is_empty());
                if let Some(comment) = comment {
                    writeln!(output, "{indent}/// {}", doc_sentence(comment)).unwrap();
                } else if kind == "field" {
                    writeln!(output, "{indent}/// {origin} header gives no separate description for this field; see the containing C declaration.").unwrap();
                } else if kind == "constant" && source.is_some() {
                    writeln!(output, "{indent}/// {origin} header gives no separate description for this constant; see its C definition below.").unwrap();
                } else {
                    writeln!(output, "{indent}/// Raw {origin} {kind} `{name}`.").unwrap();
                }
                if let Some(source) = source.filter(|_| kind != "field") {
                    if source.alternatives.is_empty() {
                        if source.header.starts_with("project/") {
                            writeln!(output, "{indent}///\n{indent}/// Defined in Miggy1200 `{}`.", source.header.trim_start_matches("project/")).unwrap();
                        } else {
                            writeln!(output, "{indent}///\n{indent}/// Defined in NDK `{}`.", source.header).unwrap();
                        }
                    } else {
                        writeln!(output, "{indent}///\n{indent}/// NDK declarations vary by header or condition; Rust value above is from this build.").unwrap();
                    }
                    writeln!(output, "{indent}/// ```c").unwrap();
                    if !source.alternatives.is_empty() { writeln!(output, "{indent}/// // {}", source.header).unwrap(); }
                    for line in source.declaration.lines() {
                        writeln!(output, "{indent}/// {line}").unwrap();
                    }
                    for (header, declaration) in &source.alternatives {
                        writeln!(output, "{indent}/// // {header}\n{indent}/// {declaration}").unwrap();
                    }
                    writeln!(output, "{indent}/// ```").unwrap();
                }
                if kind == "unsafe function" {
                    writeln!(output, "{indent}///\n{indent}/// # Safety\n{indent}/// Follow the NDK contract for pointers and bit ranges.").unwrap();
                }
            }
        }
        writeln!(output, "{line}").unwrap();
    }
    output
}

fn generate_types(ndk: &Path, libraries: &[Library]) -> Res<String> {
    let include = ndk.join("Include_H");
    let project_include = Path::new(env!("CARGO_MANIFEST_DIR")).join("include");
    let netdev_header = project_include.join("devices/netdev.h");
    let sana_include = ndk.join("SANA+RoadshowTCP-IP/include");
    let sana_header = sana_include.join("devices/sana2.h");
    let use_sana_supplement = !include.join("devices/sana2.h").is_file() && sana_header.is_file();
    let mut headers = BTreeSet::new();
    collect_headers(&include, &include, &mut headers)?;
    headers.extend(libraries.iter().flat_map(|library| library.includes.iter().cloned()));
    headers.retain(|header| include.join(header).is_file());
    let mut docs = header_docs(&include, &headers)?;
    if use_sana_supplement {
        index_header("devices/sana2.h", &fs::read_to_string(&sana_header)?, &mut docs);
    }
    index_header("project/devices/netdev.h", &fs::read_to_string(&netdev_header)?, &mut docs);

    let mut wrapper = String::from("#include <exec/types.h>\n");
    for header in &headers {
        writeln!(wrapper, "#include <{header}>")?;
    }
    if use_sana_supplement {
        wrapper.push_str("#include <devices/sana2.h>\n");
    }
    wrapper.push_str("#include <devices/netdev.h>\n");

    // Macro fallback needs a real header file and a scratch build directory.
    // One directory per call: tests generate from several threads of one process.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let work = env::temp_dir().join(format!("ndkgen-{}-{}", std::process::id(), CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    fs::create_dir_all(&work)?;
    let header = work.join("ndk_all.h");
    fs::write(&header, &wrapper)?;

    let mut builder = bindgen::Builder::default()
        .formatter(bindgen::Formatter::Prettyplease)
        .header(header.to_string_lossy())
        .clang_macro_fallback_build_dir(&work)
        .clang_arg("--target=m68k-unknown-none-elf")
        // AmigaOS C aggregates use two-byte alignment, regardless of host Clang defaults.
        .clang_arg("-fpack-struct=2")
        .clang_arg("-nostdlibinc")
        .clang_arg("-ffreestanding")
        // This project's netdev ABI takes precedence if an NDK gains a header of the same name.
        .clang_arg(format!("-I{}", project_include.display()))
        .clang_arg(format!("-I{}", include.display()))
        // WA_* and friends are cast expressions that bindgen's parser rejects.
        .clang_macro_fallback()
        .use_core()
        .ctypes_prefix("core::ffi")
        .default_enum_style(bindgen::EnumVariation::Consts)
        .with_codegen_config(bindgen::CodegenConfig::TYPES | bindgen::CodegenConfig::VARS)
        .allowlist_file(".*/Include_H/.*")
        .allowlist_file(".*/include/devices/netdev\\.h")
        .blocklist_type("netdev_abi_assert_.*")
        .layout_tests(true)
        .derive_debug(false)
        // Collapse NDK ASCII-art comments so rustdoc does not treat them as
        // indented Rust code blocks or doctests.
        .generate_comments(true)
        .parse_callbacks(Box::new(CleanComments));
    if use_sana_supplement {
        builder = builder
            .clang_arg(format!("-I{}", sana_include.display()))
            .allowlist_file(".*/SANA\\+RoadshowTCP-IP/include/devices/sana2\\.h");
    }
    let result = builder.generate();
    let _ = fs::remove_dir_all(&work);
    let mut types = annotate_types(&result.map_err(|error| format!("bindgen failed: {error}"))?.to_string(), &docs);
    // BCPL pointers and strings are not numbers: give each its own type.
    for name in ["BPTR", "BSTR"] {
        let alias = format!("pub type {name} = core::ffi::c_long;");
        if !types.contains(&alias) {
            return Err(format!("NDK headers do not declare {name} as long").into());
        }
        types = types.replace(&alias, &format!("#[repr(transparent)]\n#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]\npub struct {name}(pub core::ffi::c_long);"));
    }
    Ok(types)
}

fn generate_support_library(ndk: &Path, name: &str) -> Res<String> {
    let include = ndk.join("Include_H");
    let header = include.join(format!("clib/{name}_protos.h"));
    let mut builder = bindgen::Builder::default()
        .formatter(bindgen::Formatter::Prettyplease)
        .header(header.to_string_lossy())
        .clang_arg("--target=m68k-unknown-none-elf")
        .clang_arg("-fpack-struct=2")
        .clang_arg("-nostdlibinc")
        .clang_arg("-ffreestanding")
        .clang_arg(format!("-I{}", include.display()))
        .use_core()
        .ctypes_prefix("core::ffi")
        .with_codegen_config(bindgen::CodegenConfig::FUNCTIONS)
        .allowlist_file(format!(".*/Include_H/clib/{name}_protos.h"));
    if name == "alib" {
        // NDK 3.2R4 declares these, but ships neither symbol in any link library.
        builder = builder.blocklist_function("^(fpbcd|DoTimer)$");
    } else if name == "debug" {
        // Header-only stale declaration; debug.lib has no KVPrintF symbol.
        builder = builder.blocklist_function("^KVPrintF$");
    }
    let result = builder.generate().map_err(|error| format!("{name} prototypes: {error}"))?;
    Ok(support_link_names(&result.to_string(), name == "alib"))
}

fn support_link_names(bindings: &str, fast_float: bool) -> String {
    // NDK link libraries export C names with a leading underscore.
    let bindings = if fast_float {
        bindings.replace(": FLOAT", ": u32").replace("-> FLOAT", "-> u32")
    } else {
        bindings.to_string()
    };
    let mut output = String::new();
    for line in bindings.lines() {
        if let Some(declaration) = line.trim_start().strip_prefix("pub fn ") {
            let name = declaration.split('(').next().expect("function name");
            writeln!(output, "    #[link_name = \"_{name}\"]").unwrap();
        }
        writeln!(output, "{line}").unwrap();
    }
    output
}

fn annotate_support(source: &str, module: &str, autodocs: &Autodocs) -> Res<String> {
    let mut output = String::new();
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if let Some(declaration) = line.trim_start().strip_prefix("pub fn ") {
            let name = declaration.split('(').next().unwrap_or("");
            // A long declaration is wrapped over several lines, up to its `;`.
            let end = lines[index..].iter().position(|line| line.contains(';')).map_or(lines.len(), |length| index + length + 1);
            let variadic = lines[index..end].iter().any(|line| line.contains("..."));
            let doc = autodoc(autodocs, module, name);
            if let Some(summary) = doc.and_then(|doc| autodoc_summary(doc, name)) {
                writeln!(output, "    /// {}", doc_sentence(&summary))?;
            } else if let Some(note) = supplemental::support_doc(module, name) {
                writeln!(output, "    /// {note}")?;
            } else {
                writeln!(output, "    /// Raw NDK link-library helper `{name}`.")?;
            }
            if let Some(doc) = doc {
                if let Some(canonical) = doc.lines().next().and_then(|line| line.split_whitespace().next())
                    .and_then(|heading| heading.split_once('/').map(|(_, name)| name)) {
                    if canonical != name {
                        writeln!(output, "    /// NDK documents this helper under `{canonical}`; use the Rust signature below for this spelling.")?;
                    }
                }
                emit_autodoc(&mut output, doc)?;
            }
            if let Some(note) = supplemental::support_note(module, name) {
                writeln!(output, "    ///\n    /// amiga-sys: {note}")?;
            }
            if variadic {
                writeln!(output, "    /// C variadic arguments must match the format string and the Amiga target ABI.")?;
            }
            writeln!(output, "    ///\n    /// # Safety\n    /// Follow the NDK contract for pointers and arguments.")?;
        }
        writeln!(output, "{line}")?;
    }
    Ok(output)
}

fn known_types(types: &str) -> HashSet<String> {
    let mut known = HashSet::new();
    for prefix in ["pub struct ", "pub union ", "pub type "] {
        for (index, _) in types.match_indices(prefix) {
            let rest = &types[index + prefix.len()..];
            let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).unwrap_or(rest.len());
            known.insert(rest[..end].to_string());
        }
    }
    known
}

struct TypeMap<'a> {
    known: &'a HashSet<String>,
    opaque: BTreeSet<String>,
}

impl TypeMap<'_> {
    fn named(&mut self, name: &str) -> String {
        if !self.known.contains(name) {
            self.opaque.insert(name.to_string());
        }
        format!("t::{name}")
    }

    fn rust_type(&mut self, ctype: &str) -> Res<String> {
        let stars = ctype.matches('*').count();
        let spaced = ctype.replace('*', " ");
        let mut is_const = false;
        let mut words = Vec::new();
        for word in spaced.split_whitespace() {
            match word {
                "CONST" | "const" => is_const = true,
                "volatile" | "register" => {}
                other => words.push(other),
            }
        }

        let mut output = match words.as_slice() {
            ["struct" | "union", name] => self.named(name),
            ["VOID" | "void"] if stars == 0 => return Ok("()".to_string()),
            ["VOID" | "void"] => "core::ffi::c_void".to_string(),
            ["char"] => "core::ffi::c_char".to_string(),
            ["unsigned", "char"] => "core::ffi::c_uchar".to_string(),
            ["short"] => "core::ffi::c_short".to_string(),
            ["unsigned", "short"] => "core::ffi::c_ushort".to_string(),
            ["int"] => "core::ffi::c_int".to_string(),
            ["unsigned"] | ["unsigned", "int"] => "core::ffi::c_uint".to_string(),
            ["long"] => "core::ffi::c_long".to_string(),
            ["unsigned", "long"] => "core::ffi::c_ulong".to_string(),
            [name] => self.named(name),
            _ => return Err(format!("unsupported C type '{ctype}'").into()),
        };
        for depth in 0..stars {
            let mutability = if depth == 0 && is_const { "const" } else { "mut" };
            output = format!("*{mutability} {output}");
        }
        Ok(output)
    }
}

fn is_named(ctype: &str, name: &str) -> bool {
    ctype.split_whitespace().any(|word| word == name) && !ctype.contains('*')
}

/// Emits the raw vector and returns the method that forwards to it from the
/// library's typed handle, or `None` when the vector takes its base explicitly.
/// C types a vector marked `safe` in a review table may take: values that
/// cannot name memory, and strings the handle method takes as `&CStr`.
const VALUE_TYPES: [&str; 14] = ["LONG", "ULONG", "WORD", "UWORD", "BYTE", "UBYTE", "SHORT", "USHORT", "COUNT", "UCOUNT", "FLOAT", "DOUBLE", "BOOL", "CONST_STRPTR"];

/// Vectors that return a second result in D1, which C prototypes cannot
/// say: quotient and remainder, or the two halves of a 64-bit product.
const PAIRS: [(&str, &str); 6] = [("utility", "SDivMod32"), ("utility", "UDivMod32"), ("utility", "SMult64"),
    ("utility", "UMult64"), ("utility", "SDivMod64"), ("utility", "UDivMod64")];

/// Vectors the SFD declares void although the Autodoc gives them a result.
const RETURNS: [(&str, &str, &str); 1] = [("graphics", "AndRectRegion", "BOOL")];

/// Vectors whose Autodoc gives a later version than their SFD, which would
/// put them on a handle level where older libraries do not have them.
/// (The exec pool vectors are in the same position; their reviewed methods
/// check the version when called.)
const VERSIONS: [(&str, &str, u32); 14] = [
    ("dos", "ExAllEnd", 39), ("dos", "SetOwner", 39),
    ("dos", "VolumeRequestHook", 47), ("dos", "GetCurrentDir", 47), ("dos", "PutErrStr", 47), ("dos", "ErrorOutput", 47),
    ("dos", "SelectError", 47), ("dos", "DoShellMethodTagList", 47), ("dos", "ScanStackToken", 47),
    ("exec", "Procure", 39), ("exec", "Vacate", 39),
    ("asl", "AbortAslRequest", 44), ("asl", "ActivateAslRequest", 44),
    ("icon", "BumpRevisionLength", 45),
];

/// What a review table says of one vector.
const SAFE: &str = "safe";

fn emit_function(output: &mut String, library: &Library, function: &Function, types: &mut TypeMap, autodocs: &Autodocs, review: Option<&str>) -> Res<Option<String>> {
    let explicit_base = function.params.iter().find(|param| param.regs == ["a6"]);
    if explicit_base.is_none() && library.base.is_none() {
        return Err(format!("{}: {} has no library base", library.file, function.name).into());
    }

    let mut signature = Vec::new();
    if explicit_base.is_none() {
        signature.push("__base: Base".to_string());
    }
    let mut typed: Vec<(String, String, String)> = Vec::new();
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let fast_float = matches!(library.module.as_str(), "mathffp" | "mathtrans");
    for param in &function.params {
        let rust = if param.is_varargs_words {
            "&[u32]".to_string()
        } else if param.is_function_pointer {
            "*const core::ffi::c_void".to_string()
        } else if fast_float && function.name != "SPFieee" && is_named(&param.ctype, "FLOAT") {
            "u32".to_string()
        } else if fast_float && param.ctype.trim() == "FLOAT *" {
            "*mut u32".to_string()
        } else {
            types.rust_type(&param.ctype)?
        };
        signature.push(format!("{}: {rust}", param.name));
        typed.push((param.name.clone(), rust, param.ctype.clone()));

        match param.regs.as_slice() {
            [reg] if reg == "a6" => {}
            [reg] if param.is_varargs_words => {
                values.insert(reg.clone(), format!("{}.as_ptr() as u32", param.name));
            }
            [reg] if is_named(&param.ctype, "FLOAT") && (!fast_float || function.name == "SPFieee") => {
                values.insert(reg.clone(), format!("{}.to_bits()", param.name));
            }
            [reg] if is_named(&param.ctype, "BPTR") || is_named(&param.ctype, "BSTR") => {
                values.insert(reg.clone(), format!("{}.0 as u32", param.name));
            }
            [reg] => {
                values.insert(reg.clone(), format!("{} as u32", param.name));
            }
            [high, low] if is_named(&param.ctype, "DOUBLE") => {
                values.insert(high.clone(), format!("({}.to_bits() >> 32) as u32", param.name));
                values.insert(low.clone(), format!("{}.to_bits() as u32", param.name));
            }
            regs => return Err(format!("{}: {} bad registers {regs:?}", library.file, function.name).into()),
        }
    }

    let returns_double = is_named(&function.ret, "DOUBLE");
    let returns_float = is_named(&function.ret, "FLOAT") && (!fast_float || function.name == "SPTieee");
    let ret = if fast_float && is_named(&function.ret, "FLOAT") && function.name != "SPTieee" {
        "u32".to_string()
    } else {
        types.rust_type(&function.ret)?
    };
    let returns_value = ret != "()";
    let returns_pair = PAIRS.contains(&(library.module.as_str(), function.name.as_str()));

    let saved: Vec<&str> = ["a5", "a4"].into_iter().filter(|reg| values.contains_key(*reg)).collect();
    let mut template = vec!["move.l %a6, -(%sp)".to_string()];
    for reg in &saved {
        template.push(format!("move.l %{reg}, -(%sp)"));
    }
    for reg in &saved {
        template.push(format!("move.l {{arg_{reg}}}, %{reg}"));
    }
    // The compiler names twelve registers for operands and fails ("inline assembly
    // requires more registers than available") when all twelve are inputs, as
    // graphics BltBitMap's eleven arguments and the base are. Such a vector's
    // arguments are loaded from a block instead.
    let block: Vec<&str> = if values.len() + 1 > 11 {
        ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "a0", "a1", "a2", "a3", "a4", "a5"].into_iter().filter(|reg| values.contains_key(*reg)).collect()
    } else {
        Vec::new()
    };
    if !block.is_empty() {
        template.truncate(1 + saved.len());
    }
    template.push("move.l {base}, %a6".to_string());
    if !block.is_empty() {
        template.push(format!("movem.l (%a0), {}", block.iter().map(|reg| format!("%{reg}")).collect::<Vec<_>>().join("/")));
    }
    template.push(format!("jsr ({}, %a6)", -function.lvo));
    for reg in saved.iter().rev() {
        template.push(format!("move.l (%sp)+, %{reg}"));
    }
    template.push("move.l (%sp)+, %a6".to_string());

    let mut operands = Vec::new();
    let base = explicit_base.map_or("__base".to_string(), |param| param.name.clone());
    operands.push(format!("base = in(reg) {base} as u32"));
    if !block.is_empty() {
        operands.push("inlateout(\"a0\") __block.as_ptr() as u32 => _".to_string());
        for reg in ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "a1", "a2", "a3"] {
            let out = match reg {
                "d0" if returns_value => "__d0",
                "d1" if returns_double || returns_pair => "__d1",
                _ => "_",
            };
            if SCRATCH.contains(&reg) || values.contains_key(reg) {
                operands.push(format!("lateout(\"{reg}\") {out}"));
            }
        }
    }
    for reg in saved.iter().filter(|_| block.is_empty()) {
        operands.push(format!("arg_{reg} = in(reg) {}", values[*reg]));
    }
    for reg in SCRATCH.into_iter().filter(|_| block.is_empty()) {
        let out = match reg {
            "d0" if returns_value => "__d0",
            "d1" if returns_double || returns_pair => "__d1",
            _ => "_",
        };
        operands.push(match values.get(reg) {
            Some(value) => format!("inlateout(\"{reg}\") {value} => {out}"),
            None => format!("lateout(\"{reg}\") {out}"),
        });
    }
    // An argument register is not trusted to survive the call, though the
    // convention keeps D2-D7 and A2-A6: DoubleClick of intuition 47 (AmigaOS
    // 3.2) returns with D2 changed (`OS_DEFECTS.md`), and a patch put in by
    // SetFunction may break the convention too.
    for (reg, value) in values.iter().filter(|_| block.is_empty()) {
        if !SCRATCH.contains(&reg.as_str()) && !saved.contains(&reg.as_str()) {
            operands.push(format!("inlateout(\"{reg}\") {value} => _"));
        }
    }

    let libname = library.libname.as_deref().unwrap_or("resource");
    let since = if function.version > 0 { format!(", V{}+", function.version) } else { String::new() };
    let doc = function_autodoc(autodocs, library, function);
    let note = doc.is_none().then(|| supplemental::vector_doc(&library.module, &function.name)).flatten();
    if let Some(summary) = doc.and_then(|doc| autodoc_summary(doc, &function.name)) {
        writeln!(output, "\n/// {}", doc_sentence(&summary))?;
    }
    if let Some(note) = note { writeln!(output, "\n/// {note}")?; }
    writeln!(output, "/// `{libname}` LVO -{}{since}.", function.lvo)?;
    if let Some(doc) = doc {
        if let Some(canonical) = doc.lines().next().and_then(|line| line.split_whitespace().next())
            .and_then(|heading| heading.split_once('/').map(|(_, name)| name)) {
            if canonical != function.name {
                writeln!(output, "/// NDK groups this function under `{canonical}`; follow the Rust signature below for this vector.")?;
            }
        }
        emit_autodoc(output, doc)?;
        if library.module == "locale" && function.name == "IsPrint" {
            writeln!(output, "/// Note: the NDK `IsXXXX` table calls `IsPrint` a blank-character test, while `IsBlank` is a separate vector. Treat that table entry as inconsistent; verify classification behavior on the target before relying on it.")?;
        }
    } else if note.is_none() {
        writeln!(output, "/// Local NDK Autodocs contain no entry for this vector. SFD `{}` defines its ABI; the Rust signature below is generated from it.", library.file)?;
    }
    match review {
        Some(SAFE) => writeln!(output, "///\n/// # Safety\n/// The base must be this library's, open. The arguments need nothing more.")?,
        Some(contract) => writeln!(output, "///\n/// # Safety\n/// The base must be this library's, open. {contract}")?,
        None => writeln!(output, "///\n/// # Safety\n/// Supply a valid library base and arguments according to the NDK contract.")?,
    }
    if fast_float {
        writeln!(output, "/// Motorola fast floating point values use raw `u32` bits; `SPFieee` and `SPTieee` convert to/from IEEE `f32`.")?;
    }
    if function.is_varargs {
        writeln!(output, "/// `words` contains C variadic arguments in 32-bit target ABI words, including any required terminator.")?;
        writeln!(output, "/// The caller must supply the correct words and keep referenced data valid for the call.")?;
    }
    if returns_pair {
        writeln!(output, "/// Returns the contents of D0 and of D1, in that order.")?;
    }
    writeln!(output, "#[inline(always)]")?;
    let arrow = if returns_pair { format!(" -> ({ret}, {ret})") } else if returns_value { format!(" -> {ret}") } else { String::new() };
    writeln!(output, "pub unsafe fn {}({}){arrow} {{", function.name, signature.join(", "))?;
    if returns_value {
        writeln!(output, "    let __d0: u32;")?;
    }
    if returns_double || returns_pair {
        writeln!(output, "    let __d1: u32;")?;
    }
    if !block.is_empty() {
        writeln!(output, "    let __block: [u32; {}] = [{}];", block.len(), block.iter().map(|reg| values[*reg].as_str()).collect::<Vec<_>>().join(", "))?;
    }
    writeln!(output, "    unsafe {{\n        core::arch::asm!(")?;
    for line in &template {
        writeln!(output, "            \"{line}\",")?;
    }
    for operand in &operands {
        writeln!(output, "            {operand},")?;
    }
    writeln!(output, "        );\n    }}")?;
    if returns_pair {
        writeln!(output, "    (__d0 as {ret}, __d1 as {ret})")?;
    } else if returns_double {
        writeln!(output, "    f64::from_bits(((__d0 as u64) << 32) | __d1 as u64)")?;
    } else if returns_float {
        writeln!(output, "    f32::from_bits(__d0)")?;
    } else if matches!(ret.as_str(), "t::BPTR" | "t::BSTR") {
        writeln!(output, "    {ret}(__d0 as _)")?;
    } else if returns_value {
        writeln!(output, "    __d0 as {ret}")?;
    }
    writeln!(output, "}}")?;
    if explicit_base.is_some() {
        return Ok(None);
    }
    // The handle has no C-variadic forms: each one repeats a vector that takes
    // the same arguments as an array.
    if function.is_varargs {
        return Ok(None);
    }
    let mut arguments = Vec::new();
    let mut conversions = String::new();
    for (name, rust, ctype) in &typed {
        let words: Vec<&str> = ctype.split_whitespace().collect();
        let const_tags = rust == "*const t::TagItem";
        let (kind, conversion) = if const_tags {
            ("impl Into<Option<&'a crate::Tags<'a>>>".to_string(), format!("{name}.into().map_or(core::ptr::null(), |tags| tags.as_ptr())"))
        } else if words == ["CONST_STRPTR"] {
            ("impl Into<Option<&'a core::ffi::CStr>>".to_string(), format!("{name}.into().map_or(core::ptr::null(), |text| text.as_ptr().cast())"))
        } else if words == ["BOOL"] {
            ("bool".to_string(), format!("{name} as t::BOOL"))
        } else if let Some(target) = rust.strip_prefix("*const ") {
            (format!("impl crate::IntoPtr<{target}>"), format!("{name}.into_ptr()"))
        } else if let Some(target) = rust.strip_prefix("*mut ") {
            (format!("impl crate::IntoMutPtr<{target}>"), format!("{name}.into_mut_ptr()"))
        } else {
            (rust.clone(), String::new())
        };
        if !conversion.is_empty() {
            writeln!(conversions, "        let {name} = {conversion};")?;
        }
        arguments.push(format!("{name}: {kind}"));
    }
    let pointee = match ret.as_str() {
        "t::APTR" => Some("core::ffi::c_void"),
        "t::STRPTR" => Some("core::ffi::c_uchar"),
        "t::PLANEPTR" => Some("t::UBYTE"),
        other => other.strip_prefix("*mut ").or_else(|| other.strip_prefix("*const ")),
    };
    let (returns, convert) = if let Some(pointee) = pointee {
        (format!(" -> Option<core::ptr::NonNull<{pointee}>>"), format!("core::ptr::NonNull::new(result as *mut {pointee})"))
    } else if function.ret.split_whitespace().eq(["BOOL"]) {
        (" -> bool".to_string(), "result != 0".to_string())
    } else {
        (arrow.clone(), "result".to_string())
    };
    let names: Vec<&str> = function.params.iter().map(|param| param.name.as_str()).collect();
    let mut method = String::new();
    if let Some(summary) = doc.and_then(|doc| autodoc_summary(doc, &function.name)) {
        writeln!(method, "    /// {}", doc_sentence(&summary))?;
    }
    writeln!(method, "    /// Calls [`{0}`](fn@{0}) with this library's base.", function.name)?;
    if let Some(doc) = doc {
        // The method is what a program calls: it carries the whole Autodoc too.
        let mut autodoc = String::new();
        emit_autodoc(&mut autodoc, doc)?;
        for line in autodoc.lines() {
            writeln!(method, "    {line}")?;
        }
    }
    let safe = review == Some(SAFE);
    if safe {
        if let Some(param) = function.params.iter().find(|param| !VALUE_TYPES.contains(&param.ctype.trim())) {
            return Err(format!("review {}: {} is marked safe but takes `{}`; a safe method for it must be written by hand", library.module, function.name, param.ctype.trim()).into());
        }
    } else {
        writeln!(method, "    ///\n    /// # Safety\n    /// {}", review.unwrap_or("Supply arguments according to the NDK contract."))?;
    }
    if pointee.is_some() || ret == "t::BPTR" {
        writeln!(method, "    #[must_use]")?;
    }
    writeln!(method, "    #[inline(always)]\n    pub {}fn {}{}(&self, {}){returns} {{", if safe { "" } else { "unsafe " }, function.name, if arguments.iter().any(|argument| argument.contains("'a")) { "<'a>" } else { "" }, arguments.join(", "))?;
    method.push_str(&conversions);
    writeln!(method, "        // SAFETY: the handle holds the open base{}.\n        let result = unsafe {{ {}(self.as_raw(), {}) }};\n        {convert}\n    }}", if safe { "; the review table marks this vector safe for any argument values" } else { " and the caller upholds the rest" }, function.name, names.join(", "))?;
    Ok(Some(method))
}

/// Oldest library version the handles assume: AmigaOS 2.04.
const BASELINE: u32 = 37;

/// The baseline of a library: 37, except where AmigaOS 2.04 shipped an older one.
fn baseline(library: &Library) -> u32 {
    let name = library.libname.as_deref().unwrap_or("");
    if library.module == "rexxsyslib" {
        // rexxsyslib.library stayed at version 36 until AmigaOS 3.5.
        36
    } else if library.module != "colorwheel" && [".gadget", ".image", ".class"].iter().any(|kind| name.ends_with(kind)) {
        // The ReAction classes first shipped with AmigaOS 3.5 as version 44. The NDK
        // does not say which vectors their ClassAct predecessors had.
        44
    } else {
        BASELINE
    }
}

/// The unit a device handle opens for the device's vectors, as a Rust
/// expression. A device not listed has no `open`: nothing in the NDK says
/// which of its units can be opened without the fields a real request has.
fn device_unit(library: &Library) -> Option<&'static str> {
    match library.module.as_str() {
        "timer" => Some("t::UNIT_VBLANK"),
        // CONU_LIBRARY: no console is opened, so no window is needed.
        "console" => Some("-1i32 as u32"),
        "input" => Some("0"),
        _ => None,
    }
}

/// `dos.library` -> `Dos`, `gadgets/button.gadget` -> `Button`.
fn handle_name(libname: &str) -> String {
    let stem = libname.rsplit('/').next().unwrap_or(libname).split('.').next().unwrap_or(libname);
    let mut name = String::new();
    let mut upper = true;
    for ch in stem.chars() {
        if !ch.is_ascii_alphanumeric() {
            upper = true;
        } else if upper {
            name.push(ch.to_ascii_uppercase());
            upper = false;
        } else {
            name.push(ch);
        }
    }
    name
}

/// Emits the typed handle for a library: `Library` owns the open base and has
/// the vectors every supported version provides; `V39` and later levels are
/// reached through a version check and add the vectors that version introduced.
fn emit_handle(output: &mut String, library: &Library, methods: &BTreeMap<u32, String>) -> Res<()> {
    let name = library.libname.as_deref().unwrap_or("resource");
    let device = name.ends_with(".device");
    let resource = name.ends_with(".resource");
    let floor = methods.keys().next().copied().unwrap_or(0).max(baseline(library));
    let levels: Vec<u32> = methods.keys().copied().filter(|version| *version > floor).collect();
    let later = levels.first().map_or(String::new(), |version| format!(" [`Library::v{version}`] and later levels add the vectors of later versions."));
    writeln!(output, "\n/// `{name}`, open. Its methods are the NDK vectors.{later}")?;
    writeln!(output, "pub struct Library {{\n    base: Base,\n    /// The open, given back when dropped or when the program ends; none for\n    /// a base from elsewhere or a resource.\n    opened: Option<crate::exit::Tracked<Opened>>,\n}}\n")?;
    writeln!(output, "/// What [`Library`] opened, listed by [`crate::exit`].{}\nstruct Opened {{\n    base: Base,{}\n}}\n",
        if resource { "\n#[allow(dead_code)]" } else { "" }, if device { "\n    request: *mut t::IORequest," } else { "" })?;
    writeln!(output, "impl Library {{")?;
    if device {
        writeln!(output, "    /// Bytes of the I/O request `open` opens the device with: more than any NDK device's request.")?;
        writeln!(output, "    const REQUEST: u32 = 128;\n")?;
    }
    if let Some(unit) = device_unit(library).filter(|_| device) {
        writeln!(output, "    /// Opens `{name}` for its vectors. Closed when dropped.\n    ///\n    /// The handle's I/O request has no reply port: it is for these vectors, not for device I/O.")?;
        writeln!(output, "    pub fn open() -> Result<Self, crate::OpenError> {{")?;
        writeln!(output, "        let exec = crate::exec_base();\n        let failed = Err(crate::OpenError {{ name: NAME, version: 0 }});")?;
        writeln!(output, "        // SAFETY: ExecBase is valid for the life of the system; the request is cleared public memory of the size\n        // its message header states, and is freed only after OpenDevice fails or the device is closed.")?;
        writeln!(output, "        unsafe {{\n            let request = crate::exec::AllocMem(exec, Self::REQUEST, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<t::IORequest>();\n            if request.is_null() {{ return failed; }}")?;
        writeln!(output, "            (*request).io_Message.mn_Node.ln_Type = t::NT_MESSAGE as u8;\n            (*request).io_Message.mn_Length = Self::REQUEST as u16;")?;
        writeln!(output, "            if crate::exec::OpenDevice(exec, NAME.as_ptr().cast(), {unit}, request, 0) != 0 {{\n                crate::exec::FreeMem(exec, request.cast(), Self::REQUEST);\n                return failed;\n            }}")?;
        writeln!(output, "            Self::opened(Opened {{ base: (*request).io_Device.cast(), request }}, failed)\n        }}\n    }}\n")?;
    } else if resource {
        writeln!(output, "    /// Finds `{name}`. A resource is not closed.")?;
        writeln!(output, "    pub fn open() -> Result<Self, crate::OpenError> {{")?;
        writeln!(output, "        // SAFETY: ExecBase is valid for the life of the system and NAME is NUL-terminated.")?;
        writeln!(output, "        let base = unsafe {{ crate::exec::OpenResource(crate::exec_base(), NAME.as_ptr().cast()) }};")?;
        writeln!(output, "        if base.is_null() {{ Err(crate::OpenError {{ name: NAME, version: 0 }}) }} else {{ Ok(Self {{ base: base.cast(), opened: None }}) }}\n    }}\n")?;
    } else if library.libname.is_some() && !device {
        // nonvolatile.library locks a file while it opens: "you must open and use its
        // functionality from a DOS process, not an EXEC task" (nonvolatile.doc).
        let process_only = library.module == "nonvolatile";
        writeln!(output, "    /// Opens `{name}` at `version` or later, and never older than {floor}. Closed when dropped.{}", if process_only { " Fails from a task that is not a DOS process." } else { "" })?;
        writeln!(output, "    pub fn open(version: u32) -> Result<Self, crate::OpenError> {{")?;
        writeln!(output, "        let version = version.max({floor});")?;
        if process_only {
            writeln!(output, "        if !crate::in_process() {{ return Err(crate::OpenError {{ name: NAME, version }}); }}")?;
        }
        writeln!(output, "        // SAFETY: ExecBase is valid for the life of the system and NAME is NUL-terminated.")?;
        writeln!(output, "        let base = unsafe {{ crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), version) }};")?;
        writeln!(output, "        if base.is_null() {{ return Err(crate::OpenError {{ name: NAME, version }}); }}")?;
        writeln!(output, "        Self::opened(Opened {{ base: base.cast() }}, Err(crate::OpenError {{ name: NAME, version }}))\n    }}\n")?;
    }
    writeln!(output, "    /// Wraps a base obtained elsewhere. It is not closed when dropped.\n    ///\n    /// # Safety\n    /// `base` must be the open base of `{name}`{}, and stay open while the handle is used.", if device || resource { String::new() } else { format!(", version {floor} or later") })?;
    writeln!(output, "    pub unsafe fn from_raw(base: Base) -> Self {{ Self {{ base, opened: None }} }}\n")?;
    if !resource {
        writeln!(output, "    /// Lists what `open` opened; if there is no memory to, closes it and gives `failed`.")?;
        writeln!(output, "    #[allow(dead_code)]\n    fn opened(opened: Opened, failed: Result<Self, crate::OpenError>) -> Result<Self, crate::OpenError> {{")?;
        writeln!(output, "        let base = opened.base;\n        match crate::exit::Tracked::new(opened) {{\n            Ok(opened) => Ok(Self {{ base, opened: Some(opened) }}),\n            Err(_) => failed,\n        }}\n    }}\n")?;
    }
    writeln!(output, "    /// The parent of states made from what this handle opened (see\n    /// [`crate::exit`]); none for a base from elsewhere.")?;
    writeln!(output, "    pub fn parent(&self) -> crate::exit::Parent<'_> {{\n        self.opened.as_ref().map_or(crate::exit::Parent::NONE, |opened| opened.parent())\n    }}\n")?;
    writeln!(output, "    /// The base pointer, for raw vector calls.\n    pub fn as_raw(&self) -> Base {{ self.base }}\n")?;
    writeln!(output, "    /// The open library's version (`lib_Version`).\n    pub fn version(&self) -> u16 {{\n        // SAFETY: every library, device and resource base starts with a Library node.\n        unsafe {{ (*self.base.cast::<t::Library>()).lib_Version }}\n    }}")?;
    for version in &levels {
        writeln!(output, "\n    /// The vectors added in version {version}, if the open library is at least that version.")?;
        writeln!(output, "    pub fn v{version}(&self) -> Option<V{version}<'_>> {{\n        (self.version() >= {version}).then(|| {})\n    }}",
            levels.iter().filter(|level| *level <= version).fold("self".to_string(), |lower, level| format!("V{level}({lower})")))?;
    }
    for (_, text) in methods.iter().filter(|(version, _)| **version <= floor) {
        writeln!(output, "\n{text}")?;
    }
    let close = if device {
        "unsafe {\n                crate::exec::CloseDevice(crate::exec_base(), self.request);\n                crate::exec::FreeMem(crate::exec_base(), self.request.cast(), Library::REQUEST);\n            }"
    } else {
        "unsafe { crate::exec::CloseLibrary(crate::exec_base(), self.base.cast()) };"
    };
    if !resource {
        writeln!(output, "}}\n\nimpl Drop for Opened {{\n    fn drop(&mut self) {{\n        // SAFETY: open() opened this base, and what was made from it is gone:\n        // dropped with its owner or, if that was forgotten, before this (crate::exit).\n        {close}\n    }}\n}}")?;
    } else {
        writeln!(output, "}}\n\n/// A resource is found, not opened: nothing to give back.\nimpl Drop for Opened {{\n    fn drop(&mut self) {{}}\n}}")?;
    }
    let mut lower = "&'a Library".to_string();
    let mut target = "Library".to_string();
    for version in &levels {
        writeln!(output, "\n/// `{name}` version {version} or later: see [`Library::v{version}`].\npub struct V{version}<'a>({lower});\n")?;
        writeln!(output, "impl<'a> core::ops::Deref for V{version}<'a> {{\n    type Target = {target};\n    fn deref(&self) -> &Self::Target {{ &self.0 }}\n}}\n")?;
        writeln!(output, "impl V{version}<'_> {{\n{}}}", methods[version])?;
        lower = format!("V{version}<'a>");
        target = lower.clone();
    }
    Ok(())
}

/// The vector methods a reviewed, hand-written file defines, with the level
/// each is written for: 0 for `impl Library`, 39 for `impl V39<'_>`.
fn curated_methods(source: &str) -> Vec<(String, u32)> {
    let mut methods = Vec::new();
    let mut level = None;
    for line in source.lines() {
        if line.starts_with("impl") {
            let subject = line.trim_start_matches("impl").trim().trim_end_matches('{').trim();
            level = if subject == "Library" {
                Some(0)
            } else {
                subject.strip_prefix('V').and_then(|rest| rest.strip_suffix("<'_>")).and_then(|version| version.parse().ok())
            };
        } else if let (Some(level), Some(rest)) = (level, line.strip_prefix("    pub ")) {
            let rest = rest.strip_prefix("unsafe ").unwrap_or(rest);
            if let Some(rest) = rest.strip_prefix("fn ") {
                let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).unwrap_or(rest.len());
                methods.push((rest[..end].to_string(), level));
            }
        }
    }
    methods
}

/// Emits a library's raw vectors and, when it has a base to hold, its typed
/// handle. Returns whether a handle was emitted.
///
/// `curated` is the library's reviewed file, if it has one. Each public
/// method it gives the handle replaces the generated one, and must name a
/// vector of this library at the level that vector belongs to.
/// Reads a review table: one `Name: verdict` line per vector, where the
/// verdict is `safe` or the sentence that becomes the vector's `# Safety`
/// section. `#` starts a comment line.
fn parse_review(module: &str, source: &str) -> Res<BTreeMap<String, String>> {
    let mut table = BTreeMap::new();
    for line in source.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let Some((name, verdict)) = line.split_once(':').map(|(name, verdict)| (name.trim(), verdict.trim())) else {
            return Err(format!("review {module}: `{line}` is not `Name: verdict`").into());
        };
        if verdict.is_empty() {
            return Err(format!("review {module}: {name} has no verdict").into());
        }
        if table.insert(name.to_string(), verdict.to_string()).is_some() {
            return Err(format!("review {module}: {name} is listed twice").into());
        }
    }
    Ok(table)
}

fn emit_vectors(source: &mut String, library: &Library, types: &mut TypeMap, autodocs: &Autodocs, curated: Option<&str>, review: Option<&str>) -> Res<bool> {
    let curated = curated.map(curated_methods).unwrap_or_default();
    let review = review.map(|text| parse_review(&library.module, text)).transpose()?;
    if let Some(review) = &review {
        // The C-variadic forms repeat an array form and are covered by its entry.
        let wanted: Vec<&str> = library.functions.iter().filter(|function| !function.is_varargs).map(|function| function.name.as_str()).collect();
        if let Some(name) = review.keys().find(|name| !wanted.contains(&name.as_str())) {
            return Err(format!("review {}: {name} is not a vector of this library", library.module).into());
        }
        if let Some(name) = review.keys().find(|name| curated.iter().any(|(method, _)| method == *name)) {
            return Err(format!("review {}: {name} already has a reviewed method in {}.rs", library.module, library.module).into());
        }
        let missing: Vec<&str> = wanted.into_iter().filter(|name| !review.contains_key(*name) && !curated.iter().any(|(method, _)| method == name)).collect();
        if !missing.is_empty() {
            return Err(format!("review {}: not reviewed: {}", library.module, missing.join(", ")).into());
        }
    }
    let mut methods: BTreeMap<u32, String> = BTreeMap::new();
    let mut replaced = HashSet::new();
    for function in &library.functions {
        let verdict = review.as_ref().and_then(|review| review.get(&function.name)).map(String::as_str);
        if let Some(method) = emit_function(source, library, function, types, autodocs, verdict)? {
            let level = methods.entry(function.version).or_default();
            if curated.iter().any(|(name, _)| *name == function.name) {
                replaced.insert(function.name.as_str());
                continue;
            }
            if !level.is_empty() {
                level.push('\n');
            }
            level.push_str(&method);
        }
    }
    let floor = methods.keys().next().copied().unwrap_or(0).max(baseline(library));
    for (name, level) in &curated {
        let Some(function) = library.functions.iter().find(|function| function.name == *name && replaced.contains(name.as_str())) else {
            return Err(format!("curated {}: {name} is not a vector the {} handle has", library.module, library.libname.as_deref().unwrap_or("resource")).into());
        };
        let expected = if function.version <= floor { 0 } else { function.version };
        if *level != expected {
            let block = |level: u32| if level == 0 { "impl Library".to_string() } else { format!("impl V{level}<'_>") };
            return Err(format!("curated {}: {name} belongs in `{}`, not `{}`", library.module, block(expected), block(*level)).into());
        }
    }
    let handle = library.base.is_some() && !methods.is_empty();
    if handle {
        emit_handle(source, library, &methods)?;
    } else if !curated.is_empty() {
        return Err(format!("curated {}: the library has no handle", library.module).into());
    }
    Ok(handle)
}

/// Generates bindings into `out` and returns a one-line summary.
/// The crate includes `ndk_bindings.rs` from its `OUT_DIR`.
///
/// `curated` is a directory of reviewed files named after library modules,
/// such as `dos.rs`; each is included in its module and its methods replace
/// the generated ones.
pub fn generate(ndk: &Path, out: &Path, curated: &Path) -> Result<String, Box<dyn Error>> {
    for required in ["SFD", "FD", "Include_H"] {
        if !ndk.join(required).is_dir() {
            return Err(format!("{} has no {required} directory", ndk.display()).into());
        }
    }

    let mut paths: Vec<_> = fs::read_dir(ndk.join("SFD"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sfd"))
        .collect();
    if !paths.iter().any(|path| path.ends_with("bsdsocket_lib.sfd")) {
        paths.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("include/bsdsocket_lib.sfd"));
    }
    paths.sort();
    let mut libraries = paths.iter().map(|path| parse_sfd(path)).collect::<Res<Vec<_>>>()?;
    for (module, name, version) in VERSIONS {
        let function = libraries.iter_mut().find(|library| library.module == module)
            .and_then(|library| library.functions.iter_mut().find(|function| function.name == name))
            .ok_or_else(|| format!("version override: {module} has no vector {name}"))?;
        function.version = version;
    }
    for (module, name, ret) in RETURNS {
        let function = libraries.iter_mut().find(|library| library.module == module)
            .and_then(|library| library.functions.iter_mut().find(|function| function.name == name))
            .ok_or_else(|| format!("return override: {module} has no vector {name}"))?;
        function.ret = ret.into();
    }
    // The datatypes SFD starts at version 40, but every Autodoc entry says V39,
    // the library AmigaOS 3.0 ships.
    for function in libraries.iter_mut().filter(|library| library.module == "datatypes").flat_map(|library| &mut library.functions) {
        if function.version == 40 {
            function.version = 39;
        }
    }
    let varargs = libraries.iter().flat_map(|library| &library.functions).filter(|function| function.is_varargs).count();

    let mut verified = 0;
    let mut aliases = Vec::new();
    let mut without_fd = Vec::new();
    for library in &libraries {
        let fd = ndk.join("FD").join(library.file.replace(".sfd", ".fd"));
        if fd.is_file() {
            let (count, names) = verify_against_fd(library, &fd)?;
            verified += count;
            aliases.extend(names.into_iter().map(|name| format!("{}::{name}", library.module)));
        } else {
            without_fd.extend(library.functions.iter().map(|function| format!("{}::{}", library.module, function.name)));
        }
    }

    let mut type_source = generate_types(ndk, &libraries)?;
    let autodocs = read_autodocs(ndk)?;
    let vector_autodocs = libraries.iter().flat_map(|library| library.functions.iter().map(move |function| (library, function)))
        .filter(|(library, function)| function_autodoc(&autodocs, library, function).is_some()).count();
    let uncovered: Vec<_> = libraries.iter().flat_map(|library| library.functions.iter().map(move |function| (library, function)))
        .filter(|(library, function)| function_autodoc(&autodocs, library, function).is_none()
            && supplemental::vector_doc(&library.module, &function.name).is_none())
        .map(|(library, function)| format!("{}::{}", library.module, function.name)).collect();
    if !uncovered.is_empty() {
        return Err(format!("raw vector documentation missing for: {}", uncovered.join(", ")).into());
    }
    let support_sources = ["alib", "debug", "ddebug"]
        .map(|name| generate_support_library(ndk, name)
            .and_then(|source| annotate_support(&source, name, &autodocs))
            .map(|source| (name, source)))
        .into_iter().collect::<Res<Vec<_>>>()?;
    if support_sources.iter().any(|(_, source)| source.contains("Raw NDK link-library helper")) {
        return Err("raw link-library helper documentation missing".into());
    }
    let support_functions: usize = support_sources.iter().map(|(_, source)| source.matches("pub fn ").count()).sum();
    let constants = type_source.matches("pub const ").count();
    let known = known_types(&type_source);
    let mut types = TypeMap { known: &known, opaque: BTreeSet::new() };

    fs::create_dir_all(out)?;
    let mut modules = String::from(
        "// @generated by ndkgen. Do not edit.\n\n/// Raw C types and constants generated from local NDK headers.\n#[allow(warnings, clippy::all)]\npub mod types {\n    #![deny(missing_docs)]\n    include!(concat!(env!(\"OUT_DIR\"), \"/types.rs\"));\n}\n",
    );
    let mut total = 0;
    let mut handles: Vec<(String, String)> = Vec::new();
    let mut curated_count = 0;
    let (mut safe_count, mut contract_count) = (0, 0);
    if curated.is_dir() {
        for entry in fs::read_dir(curated)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if let Some(module) = name.strip_suffix(".rs").or_else(|| name.strip_suffix(".review")) {
                if !libraries.iter().any(|library| library.module == module) {
                    return Err(format!("curated {name}: no NDK library module is named {module}").into());
                }
            }
        }
    }
    for library in &libraries {
        let mut source = format!("// @generated by ndkgen from {}. Do not edit.\n\nuse super::types as t;\n", library.file);
        if let Some(name) = &library.libname {
            // BOOPSI gadget and image classes are loaded from a drawer of LIBS:, which the name must give.
            let drawer = if name.ends_with(".gadget") { "gadgets/" } else if name.ends_with(".image") { "images/" } else { "" };
            writeln!(source, "\n/// OpenLibrary/OpenDevice name.\npub const NAME: &core::ffi::CStr = c\"{drawer}{name}\";")?;
        }
        if let Some(base) = &library.base {
            writeln!(source, "\n/// Library base pointer.\npub type Base = {};", types.rust_type(base)?)?;
        }
        total += library.functions.len();
        let reviewed = curated.join(format!("{}.rs", library.module));
        let reviewed_source = reviewed.is_file().then(|| fs::read_to_string(&reviewed)).transpose()?;
        if let Some(text) = &reviewed_source {
            curated_count += curated_methods(text).len();
            writeln!(source, "\ninclude!({:?});", reviewed.to_string_lossy())?;
        }
        let table = curated.join(format!("{}.review", library.module));
        let table_source = table.is_file().then(|| fs::read_to_string(&table)).transpose()?;
        if curated.is_dir() && table_source.is_none() && !library.functions.is_empty() {
            return Err(format!("review {}: the library has no review table ({})", library.module, table.display()).into());
        }
        if let Some(text) = &table_source {
            let table = parse_review(&library.module, text)?;
            safe_count += table.values().filter(|verdict| *verdict == SAFE).count();
            contract_count += table.values().filter(|verdict| *verdict != SAFE).count();
        }
        if emit_vectors(&mut source, library, &mut types, &autodocs, reviewed_source.as_deref(), table_source.as_deref())? {
            if let Some(name) = &library.libname {
                handles.push((handle_name(name), library.module.clone()));
            }
        }
        fs::write(out.join(format!("{}.rs", library.module)), source)?;
        writeln!(
            modules,
            "\n/// Raw NDK vectors for `{0}`.\n#[allow(non_snake_case, unused_imports, clippy::all)]\npub mod {0} {{\n    include!(concat!(env!(\"OUT_DIR\"), \"/{0}.rs\"));\n}}",
            library.module
        )?;
    }

    // A name shared by two libraries stays reachable only through its library's module.
    let mut owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for library in &libraries {
        for function in &library.functions {
            owners.entry(&function.name).or_default().push(&library.module);
        }
    }
    modules.push('\n');
    for (name, libraries) in &owners {
        if let [module] = libraries.as_slice() {
            writeln!(modules, "pub use {module}::{name};")?;
        }
    }

    for (handle, module) in &handles {
        // `String` (string.gadget) would shadow the prelude type for glob imports.
        if handle != "String" && handles.iter().filter(|(other, _)| other == handle).count() == 1 {
            writeln!(modules, "pub use {module}::Library as {handle};")?;
        }
    }

    for name in &types.opaque {
        writeln!(type_source, "\n/// Opaque NDK C type `{name}`; use only behind raw pointers.\n#[repr(C)]\npub struct {name} {{\n    _private: [u8; 0],\n}}")?;
    }
    fs::write(out.join("types.rs"), type_source)?;
    for (name, source) in &support_sources {
        fs::write(out.join(format!("{name}.rs")), source)?;
    }
    fs::write(out.join("ndk_bindings.rs"), modules)?;

    Ok(format!(
        "{} libraries, {total} vector functions ({curated_count} reviewed methods, {safe_count} marked safe, {contract_count} with a safety contract, {varargs} varargs, {vector_autodocs} with NDK Autodocs), {support_functions} link-library functions, {constants} C header constants, {verified} named FD vectors, {} aliases and varargs verified by FD LVO, {} without FD: [{}], {} opaque types",
        libraries.len(),
        aliases.len(),
        without_fd.len(),
        without_fd.join(", "),
        types.opaque.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
    }

    #[test]
    fn exposes_ndk_constants_from_all_headers() {
        let bindings = generate_types(&fixture("constants"), &[]).unwrap();
        for name in ["RETURN_OK", "RETURN_ERROR", "RETURN_FAIL", "DOS_FLAG", "DOS_TAG"] {
            assert!(bindings.contains(&format!("pub const {name}")), "missing {name}");
        }
        assert!(bindings.contains("Defined in NDK `dos/dos.h`."));
        assert!(bindings.contains("#define RETURN_OK 0"));
    }

    #[test]
    fn includes_bundled_sana2_types_and_constants() {
        let bindings = generate_types(&fixture("constants"), &[]).unwrap();
        assert!(bindings.contains("pub struct IOSana2Req"));
        assert!(bindings.contains("pub struct Sana2DeviceQuery"));
        assert!(bindings.contains("pub const S2_DEVICEQUERY"));
        assert!(bindings.contains("Defined in NDK `devices/sana2.h`."));
    }

    #[test]
    fn includes_project_netdev_abi() {
        let bindings = generate_types(&fixture("constants"), &[]).unwrap();
        for name in ["NetDevAttach", "NetDevDrvOps", "NetDevStackOps", "NetDevTxDesc", "NetDevRxDesc", "NetDevStats"] {
            assert!(bindings.contains(&format!("pub struct {name}")), "missing {name}");
        }
        for name in ["NETDEV_CMD_ATTACH", "NETDEV_ABI_VERSION", "NDERR_BUSY"] {
            assert!(bindings.contains(&format!("pub const {name}")), "missing {name}");
        }
        assert!(bindings.contains("Defined in Miggy1200 `devices/netdev.h`."));
        assert!(bindings.contains("Raw Miggy1200 structure `NetDevAttach`."));
        assert!(bindings.contains("Raw Miggy1200 structure `NetDevDrvOps`."));
        assert!(bindings.contains("Raw Miggy1200 structure `NetDevStackOps`."));
        assert!(!bindings.contains("pub type netdev_abi_assert_"));
    }

    #[test]
    fn bcpl_pointers_and_strings_are_distinct_types() {
        let bindings = generate_types(&fixture("constants"), &[]).unwrap();
        assert!(bindings.contains("#[repr(transparent)]\n#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]\npub struct BPTR(pub core::ffi::c_long);"));
        assert!(bindings.contains("pub struct BSTR(pub core::ffi::c_long);"));
        assert!(!bindings.contains("pub type BPTR") && !bindings.contains("pub type BSTR"));
        assert!(bindings.contains("pub lock: BPTR,") && bindings.contains("pub name: BSTR,"));
    }

    #[test]
    fn annotates_raw_types_and_fields() {
        let mut docs = HeaderDocs::default();
        index_header("classes/requester.h", "struct TagItem *or_Attrs;", &mut docs);
        index_header("utility/tagitem.h", "struct TagItem\n{\n Tag ti_Tag; /* identifies data */\n ULONG ti_Data; /* type-specific data */\n};", &mut docs);
        index_header("utility/tagitem.h", "typedef ULONG Tag;", &mut docs);
        index_header("intuition/gadgetclass.h", "#define GA_ID (GA_Dummy+16)\n /* (UWORD) Gadget ID assigned by application */", &mut docs);
        let bindings = annotate_types("pub type Tag = ULONG;\npub struct TagItem {\n    pub ti_Tag: Tag,\n    pub ti_Data: ULONG,\n}\npub const GA_ID: u32 = 42;\n", &docs);
        assert!(bindings.contains("Defined in NDK `utility/tagitem.h`."));
        assert!(!bindings.contains("classes/requester.h"));
        assert!(bindings.contains("Tag ti_Tag; /* identifies data */"));
        assert!(bindings.contains("    /// identifies data"));
        assert!(bindings.contains("    /// type-specific data"));
        assert!(bindings.contains("/// (UWORD) Gadget ID assigned by application"));
        assert!(bindings.contains("typedef ULONG Tag;"));
    }

    #[test]
    fn shows_conflicting_ndk_macros_without_claiming_one_origin() {
        let mut docs = HeaderDocs::default();
        index_header("one.h", "#define PICK 1", &mut docs);
        index_header("two.h", "#define PICK 2", &mut docs);
        let bindings = annotate_types("pub const PICK: u32 = 2;\n", &docs);
        assert!(bindings.contains("NDK declarations vary by header or condition"));
        assert!(bindings.contains("// one.h\n/// #define PICK 1"));
        assert!(bindings.contains("// two.h\n/// #define PICK 2"));
    }

    #[test]
    fn cleans_indented_c_comments_for_rustdoc() {
        use bindgen::callbacks::ParseCallbacks;
        assert_eq!(CleanComments.process_comment("\t * Information\n\t * status [bits]"),
            Some("Information status \\[bits\\]".into()));
    }

    #[test]
    fn associates_header_section_with_undocumented_constant() {
        let mut docs = HeaderDocs::default();
        index_header("intuition.h", "/* Window attributes */\n#define WA_Width (WA_Dummy+3)\n", &mut docs);
        let bindings = annotate_types("pub const WA_Width: u32 = 3;\n", &docs);
        assert!(bindings.contains("/// Window attributes"));
    }

    #[test]
    fn reviewed_inet_addr_matches_socket_pragma() {
        let Some(ndk) = std::env::var_os("AMIGA_NDK") else { return };
        let pragmas = Path::new(&ndk).join("SANA+RoadshowTCP-IP/netinclude/pragmas/bsdsocket_pragmas.h");
        if !pragmas.exists() { return; } // The extra TCP/IP headers are optional.
        let bytes = fs::read(pragmas).unwrap();
        let declarations = String::from_utf8_lossy(&bytes);
        let library = parse_sfd(&Path::new(env!("CARGO_MANIFEST_DIR")).join("include/bsdsocket_lib.sfd")).unwrap();
        let vector = library.functions.iter().find(|f| f.name == "inet_addr").unwrap();
        let args: Vec<_> = vector.params.iter().flat_map(|p| &p.regs).map(String::as_str).collect();
        let pragma = format!("amicall(SocketBase,0x{:03x},inet_addr({}))", vector.lvo, args.join(","));
        assert!(declarations.contains(&pragma), "socket ABI mismatch: {pragma}");
    }

    #[test]
    fn alib_uses_c_symbols_and_ffp_bits() {
        let bindings = "unsafe extern \"C\" {\n    pub fn FastRand(seed: ULONG) -> ULONG;\n    pub fn afp(text: CONST_STRPTR) -> FLOAT;\n    pub fn fpa(value: FLOAT, text: STRPTR) -> LONG;\n}\n";
        let output = support_link_names(bindings, true);
        assert!(output.contains("#[link_name = \"_FastRand\"]"));
        assert!(output.contains("#[link_name = \"_afp\"]"));
        assert!(output.contains("pub fn afp(text: CONST_STRPTR) -> u32"));
        assert!(output.contains("pub fn fpa(value: u32, text: STRPTR)"));
        let docs = annotate_support(&output, "alib", &HashMap::new()).unwrap();
        assert!(docs.contains("Raw NDK link-library helper `FastRand`"));
        let notes = annotate_support("unsafe extern \"C\" {\n    pub fn DGetChar() -> LONG;\n}\n", "ddebug", &HashMap::new()).unwrap();
        assert!(notes.contains("/// amiga-sys: `ddebug.lib` reads nothing") && notes.find("amiga-sys:") < notes.find("pub fn DGetChar"));
    }

    #[test]
    fn variadic_note_does_not_depend_on_how_the_declaration_is_wrapped() {
        let note = "C variadic arguments must match";
        let wrapped = "unsafe extern \"C\" {\n    pub fn Long(\n        first: ULONG,\n        ...\n    ) -> ULONG;\n    pub fn Fixed(value: ULONG) -> ULONG;\n}\n";
        let docs = annotate_support(wrapped, "alib", &HashMap::new()).unwrap();
        assert_eq!(docs.matches(note).count(), 1);
        assert!(docs.find(note).unwrap() < docs.find("pub fn Long").unwrap());
        let one_line = "unsafe extern \"C\" {\n    pub fn Short(first: ULONG, ...) -> ULONG;\n}\n";
        assert_eq!(annotate_support(one_line, "alib", &HashMap::new()).unwrap().matches(note).count(), 1);
    }

    #[test]
    fn generates_link_library_headers_and_variadics() {
        let ndk = fixture("support");
        let alib = generate_support_library(&ndk, "alib").unwrap();
        let debug = generate_support_library(&ndk, "debug").unwrap();
        let ddebug = generate_support_library(&ndk, "ddebug").unwrap();
        assert!(alib.contains("#[link_name = \"_FastRand\"]"));
        assert!(alib.contains("pub fn DoMethod("));
        assert!(alib.contains("..."));
        assert!(!alib.contains("pub fn fpbcd("));
        assert!(!alib.contains("pub fn DoTimer("));
        assert!(debug.contains("#[link_name = \"_KPrintF\"]"));
        assert!(!debug.contains("pub fn KVPrintF("));
        assert!(ddebug.contains("#[link_name = \"_DPrintF\"]"));
    }

    #[test]
    fn fast_float_vectors_keep_ffp_bits() {
        let library = Library {
            module: "mathtrans".into(), file: "mathtrans_lib.sfd".into(),
            libname: Some("mathtrans.library".into()), base: Some("MathTransBase".into()),
            includes: vec![], functions: vec![],
        };
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut output = String::new();
        for (name, param, ret) in [
            ("SPSin", "FLOAT", "FLOAT"),
            ("SPFieee", "FLOAT", "FLOAT"),
            ("SPTieee", "FLOAT", "FLOAT"),
        ] {
            let function = Function {
                name: name.into(), ret: ret.into(),
                params: vec![Param { name: "value".into(), ctype: param.into(),
                    is_function_pointer: false, is_varargs_words: false, regs: vec!["d0".into()] }],
                lvo: 30, version: 0, is_alias: false, is_varargs: false,
            };
            emit_function(&mut output, &library, &function, &mut types, &HashMap::new(), None).unwrap();
        }
        assert!(output.contains("pub unsafe fn SPSin(__base: Base, value: u32) -> u32"));
        assert!(output.contains("pub unsafe fn SPFieee(__base: Base, value: t::FLOAT) -> u32"));
        assert!(output.contains("pub unsafe fn SPTieee(__base: Base, value: u32) -> t::FLOAT"));
    }

    #[test]
    fn parses_vectors_aliases_and_skipped_entries() {
        let library = parse_sfd(&fixture("sample_lib.sfd")).unwrap();
        let names: Vec<_> = library.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["First", "FirstAlias", "FirstTags", "Second"]);
        assert_eq!(library.functions.iter().map(|f| f.lvo).collect::<Vec<_>>(), [30, 30, 30, 42]);
        assert_eq!(library.functions.iter().map(|f| f.is_alias).collect::<Vec<_>>(), [false, true, false, false]);
        assert_eq!(verify_against_fd(&library, &fixture("sample_lib.fd")).unwrap(),
            (2, vec!["FirstAlias".into(), "FirstTags".into()]));
    }

    #[test]
    fn excludes_graphics_vectors_marked_private_by_ndk_autodoc() {
        let library = parse_sfd(&fixture("graphics_lib.sfd")).unwrap();
        assert_eq!(library.functions.iter().map(|function| function.name.as_str()).collect::<Vec<_>>(), ["NextPublic"]);
        assert_eq!(library.functions[0].lvo, 36);
    }

    #[test]
    fn maps_public_variadics_to_word_slices_and_skips_private_entries() {
        let library = parse_sfd(&fixture("varargs_lib.sfd")).unwrap();
        assert_eq!(library.functions.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["TagsA", "Tags", "FormatA", "Format"]);
        assert_eq!(library.functions.iter().map(|f| f.lvo).collect::<Vec<_>>(), [30, 30, 36, 36]);
        assert_eq!(verify_against_fd(&library, &fixture("varargs_lib.fd")).unwrap(),
            (2, vec!["Tags".into(), "Format".into()]));
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut output = String::new();
        for function in &library.functions {
            emit_function(&mut output, &library, function, &mut types, &HashMap::new(), None).unwrap();
        }
        assert!(output.contains("pub unsafe fn Tags(__base: Base, value: t::ULONG, words: &[u32])"));
        assert!(output.contains("pub unsafe fn Format(__base: Base, value: t::ULONG, words: &[u32])"));
        assert!(output.contains("inlateout(\"a0\") words.as_ptr() as u32"));
        assert!(output.contains("inlateout(\"a1\") words.as_ptr() as u32"));
        assert!(!output.contains("Hidden"));
        let mut wrong = parse_sfd(&fixture("varargs_lib.sfd")).unwrap();
        wrong.functions[1].params.last_mut().unwrap().regs = vec!["a1".into()];
        assert!(verify_against_fd(&wrong, &fixture("varargs_lib.fd")).is_err());
    }

    #[test]
    fn rejects_public_vector_missing_from_fd() {
        let library = parse_sfd(&fixture("missing_lib.sfd")).unwrap();
        assert!(verify_against_fd(&library, &fixture("missing_lib.fd")).is_err());
    }

    #[test]
    fn rejects_wrong_vector_or_registers() {
        let mut library = parse_sfd(&fixture("sample_lib.sfd")).unwrap();
        library.functions[0].lvo = 36;
        assert!(verify_against_fd(&library, &fixture("sample_lib.fd")).is_err());
        library.functions[0].lvo = 30;
        library.functions[1].params[0].regs = vec!["a0".into()];
        assert!(verify_against_fd(&library, &fixture("sample_lib.fd")).is_err());
    }

    #[test]
    fn indexes_ndk_autodoc_pages_by_function_and_library() {
        let mut docs = HashMap::new();
        index_autodocs("TABLE OF CONTENTS\n\x0cexec.library/AbortIO  exec.library/AbortIO\n   NAME\n\tAbortIO - abort I/O\n\x0cother.library/AbortIO  other.library/AbortIO\n   NAME\n\tOther AbortIO\n", &mut docs);
        assert!(autodoc(&docs, "exec", "AbortIO").unwrap().contains("abort I/O"));
        assert!(autodoc(&docs, "other", "AbortIO").unwrap().contains("Other AbortIO"));
        assert!(autodoc(&docs, "dos", "AbortIO").is_none());
        let mut unique = HashMap::new();
        index_autodocs("\x0cexec.library/OnlyHere\n NAME\n OnlyHere -- exec only\n", &mut unique);
        assert!(autodoc(&unique, "dos", "OnlyHere").is_none());
        index_autodocs("\x0ccard.resource/OwnCard\n NAME\n OwnCard -- card\n\x0cworkbench.library/WBInfo\n NAME\n WBInfo -- workbench\n\x0cpage_gc/PAGE_GetClass\n NAME\n PAGE_GetClass -- page\n\x0cvirtual_gc/VIRTUAL_GetClass\n NAME\n VIRTUAL_GetClass -- virtual\n", &mut unique);
        for (module, function) in [("cardres", "OwnCard"), ("wb", "WBInfo"),
            ("layout", "PAGE_GetClass"), ("virtual_", "VIRTUAL_GetClass")] {
            assert!(autodoc(&unique, module, function).is_some());
        }
        assert_eq!(autodoc_summary("NAME\n AbortIO -- abort I/O\n", "AbortIO"), Some("abort I/O".into()));
    }

    #[test]
    fn indexes_local_guide_and_bundled_c_autodocs() {
        let mut docs = HashMap::new();
        index_amigaguide("@Node \"CloseWorkbenchObjectA()\" \"workbench.library/CloseWorkbenchObjectA\"\n@{b} NAME@{ub}\n CloseWorkbenchObjectA -- @{\"Close\" Link \"printer/Close()\"} drawer\n@EndNode\n", &mut docs);
        index_c_autodocs("/****** trackfile.device/TFStartUnitTagList ****\n*   NAME\n*   TFStartUnitTagList -- start unit\n*/\n", &mut docs);
        assert_eq!(autodoc_summary(autodoc(&docs, "wb", "CloseWorkbenchObjectA").unwrap(), "CloseWorkbenchObjectA"), Some("Close drawer".into()));
        assert_eq!(autodoc_summary(autodoc(&docs, "trackfile", "TFStartUnitTagList").unwrap(), "TFStartUnitTagList"), Some("start unit".into()));
    }

    #[test]
    fn matches_ndk_group_pages_and_spelling_variants() {
        let mut docs = HashMap::new();
        index_autodocs("\x0clocale.library/IsXXXX\n NAME\n IsXXXX -- classify character\n\x0cgraphics.library/GfxLookUP\n NAME\n GfxLookUP -- find node\n\x0cgraphics.library/SetRPAttrA\n NAME\n SetRPAttrA -- change rastport\n", &mut docs);
        assert!(autodoc(&docs, "locale", "IsDigit").unwrap().contains("classify character"));
        assert!(autodoc(&docs, "graphics", "GfxLookUp").unwrap().contains("find node"));
        assert!(autodoc(&docs, "graphics", "SetRPAttrs").unwrap().contains("change rastport"));
        assert!(autodoc(&docs, "dos", "IsDigit").is_none());
    }

    #[test]
    fn varargs_alias_reuses_array_form_autodoc() {
        let mut docs = HashMap::new();
        index_autodocs("\x0cintuition.library/OpenWindowTagList\n NAME\n OpenWindowTagList -- opens a window\n", &mut docs);
        let library = Library {
            module: "intuition".into(), file: "intuition_lib.sfd".into(), libname: None, base: None, includes: Vec::new(),
            functions: ["OpenWindowTagList", "OpenWindowTags"].into_iter().map(|name| Function {
                name: name.into(), ret: "void".into(), params: Vec::new(), lvo: 606,
                version: 36, is_alias: false, is_varargs: name.ends_with("Tags"),
            }).collect(),
        };
        assert!(function_autodoc(&docs, &library, &library.functions[1]).unwrap().contains("opens a window"));
    }

    fn typed_source() -> String {
        let library = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut source = String::new();
        assert!(emit_vectors(&mut source, &library, &mut types, &HashMap::new(), None, None).unwrap());
        source
    }

    #[test]
    fn handle_methods_carry_the_whole_autodoc() {
        let library = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        let mut autodocs = HashMap::new();
        index_autodocs("contents\x0ctyped.library/Plain\n\n   NAME\n\tPlain -- do the plain thing\n\n   FUNCTION\n\tDoes it twice.\n", &mut autodocs);
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut source = String::new();
        emit_vectors(&mut source, &library, &mut types, &autodocs, None, None).unwrap();
        let method = &source[..source.find("pub unsafe fn Plain(&self").unwrap()];
        let method = &method[method.rfind("#[inline(always)]\n    pub unsafe fn").map_or(0, |index| index)..];
        assert!(method.contains("    /// do the plain thing\n"), "{method}");
        assert!(method.contains("    /// NDK Autodoc:\n    /// ```text\n"), "{method}");
        assert!(method.contains("    /// \tDoes it twice."), "{method}");
    }

    #[test]
    fn names_handles_after_their_libraries() {
        assert_eq!(handle_name("dos.library"), "Dos");
        assert_eq!(handle_name("gadgets/button.gadget"), "Button");
        assert_eq!(handle_name("timer.device"), "Timer");
        assert_eq!(handle_name("mathieeedoubbas.library"), "Mathieeedoubbas");
    }

    #[test]
    fn handle_methods_take_strings_tags_and_flags_as_rust_types() {
        let source = typed_source();
        for signature in [
            "pub unsafe fn OpenIt<'a>(&self, name: impl Into<Option<&'a core::ffi::CStr>>, mode: t::LONG) -> t::BPTR {",
            "pub unsafe fn CloseIt(&self, file: t::BPTR) -> bool {",
            "pub unsafe fn MakeWindowA<'a>(&self, newWindow: impl crate::IntoPtr<t::NewWindow>, tags: impl Into<Option<&'a crate::Tags<'a>>>) -> Option<core::ptr::NonNull<t::Window>> {",
            "pub unsafe fn Change(&self, window: impl crate::IntoMutPtr<t::Window>, active: bool, data: t::APTR) {",
            "pub unsafe fn Plain(&self, value: t::ULONG, small: t::WORD) -> t::LONG {",
        ] {
            assert!(source.contains(signature), "missing: {signature}");
        }
        assert!(source.contains("let name = name.into().map_or(core::ptr::null(), |text| text.as_ptr().cast());"));
        assert!(source.contains("let tags = tags.into().map_or(core::ptr::null(), |tags| tags.as_ptr());"));
        assert!(source.contains("let active = active as t::BOOL;"));
        assert!(source.contains("let window = window.into_mut_ptr();"));
        assert!(source.contains("let newWindow = newWindow.into_ptr();"));
    }

    #[test]
    fn handle_methods_return_checked_pointers_and_bools() {
        let source = typed_source();
        for signature in [
            "pub unsafe fn Allocate(&self, size: t::ULONG) -> Option<core::ptr::NonNull<core::ffi::c_void>> {",
            "pub unsafe fn Name(&self, ) -> Option<core::ptr::NonNull<core::ffi::c_uchar>> {",
            "pub unsafe fn Planes(&self, ) -> Option<core::ptr::NonNull<t::UBYTE>> {",
        ] {
            assert!(source.contains(signature), "missing: {signature}");
        }
        assert!(source.contains("core::ptr::NonNull::new(result as *mut t::Window)"));
        assert!(source.contains("        result != 0\n"));
        // A pointer or BPTR result cannot be dropped unnoticed.
        assert_eq!(source.matches("#[must_use]").count(), 5);
        // No handle method returns a raw pointer.
        for line in source.lines().filter(|line| line.contains("(&self")) {
            assert!(!line.contains("-> *"), "raw pointer result: {line}");
        }
    }

    #[test]
    fn raw_vectors_carry_bptr_as_its_own_type() {
        let source = typed_source();
        assert!(source.contains("pub unsafe fn OpenIt(__base: Base, name: t::CONST_STRPTR, mode: t::LONG) -> t::BPTR {"));
        assert!(source.contains("inlateout(\"d1\") file.0 as u32 => _"));
        assert!(source.contains("    t::BPTR(__d0 as _)\n"));
    }

    /// A vector may return with its argument registers changed, whatever the
    /// convention says: DoubleClick of intuition 47 returns with D2 changed.
    /// The compiler must not keep a value in one across the call.
    #[test]
    fn argument_registers_are_not_trusted_to_survive_the_call() {
        let source = typed_source();
        assert!(source.contains("inlateout(\"d2\") mode as u32 => _"), "{source}");
        assert!(!source.contains("in(\"d2\")"));
    }

    #[test]
    fn handle_has_no_variadic_methods_but_raw_vectors_do() {
        let source = typed_source();
        assert!(source.contains("pub unsafe fn MakeWindow(__base: Base, newWindow: *const t::NewWindow, words: &[u32])"));
        assert!(!source.contains("pub unsafe fn MakeWindow(&self"));
        assert!(!source.lines().any(|line| line.contains("(&self") && line.contains("&[u32]")));
    }

    #[test]
    fn later_versions_are_separate_levels() {
        let source = typed_source();
        // The handle itself never opens below AmigaOS 2.04.
        assert!(source.contains("let version = version.max(37);"));
        assert!(source.contains("pub fn v39(&self) -> Option<V39<'_>> {\n        (self.version() >= 39).then(|| V39(self))"));
        assert!(source.contains("pub fn v40(&self) -> Option<V40<'_>> {\n        (self.version() >= 40).then(|| V40(V39(self)))"));
        assert!(source.contains("pub struct V39<'a>(&'a Library);"));
        assert!(source.contains("pub struct V40<'a>(V39<'a>);"));
        let library = &source[source.find("impl Library {").unwrap()..source.find("impl Drop for Opened").unwrap()];
        let v39 = &source[source.find("impl V39<'_> {").unwrap()..source.find("pub struct V40").unwrap()];
        let v40 = &source[source.find("impl V40<'_> {").unwrap()..];
        assert!(library.contains("fn Plain(&self") && !library.contains("fn Newer(") && !library.contains("fn Newest("));
        assert!(v39.contains("fn Newer(&self") && !v39.contains("fn Newest(") && !v39.contains("fn Plain("));
        assert!(v40.contains("fn Newest(&self") && !v40.contains("fn Newer("));
        // Version 36 vectors belong to the handle: every supported system has them.
        assert!(library.contains("fn Old36(&self"));
    }

    #[test]
    fn handle_closes_only_a_library_it_opened() {
        let source = typed_source();
        assert!(source.contains("pub fn open(version: u32) -> Result<Self, crate::OpenError>"));
        assert!(source.contains("pub unsafe fn from_raw(base: Base) -> Self { Self { base, opened: None } }"));
        // What it opened is listed for exit and closed by the listed state's drop.
        assert!(source.contains("crate::exit::Tracked::new(opened)"));
        assert!(source.contains("impl Drop for Opened {"));
        assert!(source.contains("crate::exec::CloseLibrary(crate::exec_base(), self.base.cast())"));
        assert!(!source.contains("impl Drop for Library"));
        let mut device = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        device.libname = Some("typed.device".into());
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut output = String::new();
        assert!(emit_vectors(&mut output, &device, &mut types, &HashMap::new(), None, None).unwrap());
        assert!(!output.contains("pub fn open("), "a device whose unit the generator does not know has no open");
        device.module = "timer".into();
        let mut output = String::new();
        assert!(emit_vectors(&mut output, &device, &mut types, &HashMap::new(), None, None).unwrap());
        assert!(output.contains("pub fn open() -> Result<Self, crate::OpenError>") && !output.contains("OpenLibrary"), "a device is opened with OpenDevice");
        assert!(output.contains("t::UNIT_VBLANK, request, 0)"));
        assert!(output.contains("crate::exec::CloseDevice(crate::exec_base(), self.request);"));
        assert!(output.contains("pub unsafe fn from_raw(base: Base) -> Self { Self { base, opened: None } }"));
        assert!(output.contains("Self::opened(Opened { base: (*request).io_Device.cast(), request }, failed)"));
        device.libname = Some("typed.resource".into());
        device.module = "typed".into();
        let mut output = String::new();
        assert!(emit_vectors(&mut output, &device, &mut types, &HashMap::new(), None, None).unwrap());
        assert!(output.contains("pub fn open() -> Result<Self, crate::OpenError>") && output.contains("OpenResource"));
        assert!(output.contains("Ok(Self { base: base.cast(), opened: None })"), "a resource is never closed");
    }

    #[test]
    fn library_first_available_after_baseline_opens_at_its_own_version() {
        let mut library = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        library.functions.retain(|function| function.version >= 39);
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut output = String::new();
        emit_vectors(&mut output, &library, &mut types, &HashMap::new(), None, None).unwrap();
        assert!(output.contains("let version = version.max(39);"));
        assert!(!output.contains("pub struct V39"), "the floor is not a level");
        assert!(output.contains("pub struct V40<'a>(&'a Library);"));
    }

    fn curated(text: &str) -> Res<String> {
        let library = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut source = String::new();
        emit_vectors(&mut source, &library, &mut types, &HashMap::new(), Some(text), None).map(|_| source)
    }

    #[test]
    fn reviewed_method_replaces_generated_one_and_keeps_raw_vector() {
        let source = curated("impl Library {\n    /// Reviewed.\n    pub fn Plain(&self, value: u32) -> i32 { 0 }\n    fn helper(&self) {}\n}\n\nimpl V39<'_> {\n    pub unsafe fn Newer(&self) {}\n}\n").unwrap();
        assert!(!source.contains("pub unsafe fn Plain(&self"));
        assert!(!source.contains("pub unsafe fn Newer(&self"));
        assert!(source.contains("pub unsafe fn Plain(__base: Base"));
        assert!(source.contains("pub unsafe fn Old36(&self"), "other methods stay generated");
        assert!(source.contains("pub struct V39<'a>(&'a Library);"), "a level stays even when all its methods are reviewed");
        assert!(source.contains("impl V39<'_> {\n}"));
    }

    #[test]
    fn reviewed_method_must_be_a_vector_of_its_library() {
        let error = curated("impl Library {\n    pub fn Missing(&self) {}\n}\n").unwrap_err().to_string();
        assert_eq!(error, "curated typed: Missing is not a vector the typed.library handle has");
        // The handle has no C-variadic forms to replace.
        assert!(curated("impl Library {\n    pub fn MakeWindow(&self) {}\n}\n").is_err());
    }

    #[test]
    fn reviewed_method_must_sit_at_its_vectors_version_level() {
        let error = curated("impl Library {\n    pub fn Newer(&self) {}\n}\n").unwrap_err().to_string();
        assert_eq!(error, "curated typed: Newer belongs in `impl V39<'_>`, not `impl Library`");
        let error = curated("impl V40<'_> {\n    pub fn Plain(&self) {}\n}\n").unwrap_err().to_string();
        assert_eq!(error, "curated typed: Plain belongs in `impl Library`, not `impl V40<'_>`");
        // Methods of the file's own types are not vectors and are not checked.
        assert!(curated("impl<'a> File<'a> {\n    pub fn as_raw(&self) {}\n}\nimpl Drop for File<'_> {\n    fn drop(&mut self) {}\n}\n").is_ok());
    }

    fn reviewed(table: &str) -> Res<String> {
        let library = parse_sfd(&fixture("typed_lib.sfd")).unwrap();
        let mut types = TypeMap { known: &HashSet::new(), opaque: BTreeSet::new() };
        let mut source = String::new();
        let curated = "impl Library {\n    pub fn Plain(&self) {}\n}\n";
        emit_vectors(&mut source, &library, &mut types, &HashMap::new(), Some(curated), Some(table)).map(|_| source)
    }

    /// Every vector of the fixture but `Plain`, which has a reviewed method.
    const TABLE: &str = "# a comment\nOpenIt: safe\nCloseIt: `file` must be open.\nMakeWindowA: The tags must be right.\nChange: `window` must be open.\nAllocate: safe\nName: safe\nPlanes: safe\nOld36: safe\nNewer: `window` must be open.\nNewest: safe\n";

    #[test]
    fn review_table_makes_methods_safe_or_gives_them_their_contract() {
        let source = reviewed(TABLE).unwrap();
        assert!(source.contains("    pub fn OpenIt<'a>(&self, name: impl Into<Option<&'a core::ffi::CStr>>, mode: t::LONG) -> t::BPTR {"));
        assert!(source.contains("    pub fn Allocate(&self, size: t::ULONG)"));
        assert!(source.contains("    /// # Safety\n    /// `file` must be open.\n    #[inline(always)]\n    pub unsafe fn CloseIt(&self"));
        assert!(source.contains("/// The base must be this library's, open. `file` must be open.\n#[inline(always)]\npub unsafe fn CloseIt(__base: Base"));
        assert!(source.contains("pub unsafe fn OpenIt(__base: Base"), "a raw vector is never safe: its base is unchecked");
        // The table lists neither the C-variadic form nor the raw vector under a hand-written method.
        assert_eq!(source.matches("according to the NDK contract").count(), 2);
    }

    #[test]
    fn review_table_must_cover_every_vector_once() {
        let error = reviewed(&TABLE.replace("Newest: safe\n", "").replace("Name: safe\n", "")).unwrap_err().to_string();
        assert_eq!(error, "review typed: not reviewed: Name, Newest");
        let error = reviewed(&format!("{TABLE}Plain: safe\n")).unwrap_err().to_string();
        assert_eq!(error, "review typed: Plain already has a reviewed method in typed.rs");
        let error = reviewed(&format!("{TABLE}Missing: safe\n")).unwrap_err().to_string();
        assert_eq!(error, "review typed: Missing is not a vector of this library");
        let error = reviewed(&format!("{TABLE}Newest: safe\n")).unwrap_err().to_string();
        assert_eq!(error, "review typed: Newest is listed twice");
        assert_eq!(reviewed("Newest\n").unwrap_err().to_string(), "review typed: `Newest` is not `Name: verdict`");
    }

    #[test]
    fn vector_that_takes_a_pointer_cannot_be_marked_safe() {
        for (name, ctype) in [("CloseIt", "BPTR"), ("Change", "struct Window *"), ("MakeWindowA", "CONST struct NewWindow *")] {
            let line = TABLE.lines().find(|line| line.starts_with(name)).unwrap();
            let error = reviewed(&TABLE.replace(line, &format!("{name}: safe"))).unwrap_err().to_string();
            assert_eq!(error, format!("review typed: {name} is marked safe but takes `{ctype}`; a safe method for it must be written by hand"));
        }
    }
}
