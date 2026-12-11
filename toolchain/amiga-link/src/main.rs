//! Linker driver used by rustc for `m68020-unknown-amigaos`.
//!
//! rustc emits GNU ld arguments. This assembles the AmigaOS startup code,
//! links ELF with LLD, and converts it to Hunk because AmigaDOS
//! begins execution at the first byte of the first hunk.

mod icon;
mod symbols;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const CRT0: &str = include_str!("crt0-llvm.s");
const ALIB: &str = include_str!("alib-llvm.s");
const TLS: &str = include_str!("tls.c");
const FPU_FLOAT: &str = include_str!("float-fpu.s");
/// Hardware 64-bit divides; assembled with `FPU_FLOAT` as one object.
const INT_DIVIDE: &str = include_str!("int-divide.s");
const LINKER_SCRIPT: &str = include_str!("../amiga.ld");
/// The output section in `LINKER_SCRIPT` that receives over-aligned data.
const ALIGNED_SECTION: &str = ".aligned 0x40000000 : { }";
/// Main thread stack in bytes unless the link passes `--stack=BYTES`.
const DEFAULT_STACK_SIZE: u32 = 256 * 1024;
const MIN_STACK_SIZE: u32 = 8 * 1024;

#[derive(Debug, Default, PartialEq)]
struct LinkRequest {
    handler: bool,
    stack_size: Option<u32>,
    output: Option<OsString>,
    search_paths: Vec<OsString>,
    libraries: Vec<OsString>,
    inputs: Vec<OsString>,
}

/// Flags that take a separate value and are handled by the LLVM link plan.
fn ignored_with_value(argument: &str) -> bool {
    matches!(argument, "-z" | "-plugin" | "-m" | "--hash-style" | "--version-script")
}

fn parse_arguments(arguments: Vec<OsString>) -> Result<LinkRequest, String> {
    let mut request = LinkRequest::default();
    let mut iterator = arguments.into_iter();
    while let Some(argument) = iterator.next() {
        let text = argument.to_string_lossy();
        if text == "-o" {
            request.output = Some(iterator.next().ok_or("-o needs a path")?);
        } else if text == "--handler" {
            request.handler = true;
        } else if let Some(size) = text.strip_prefix("--stack=") {
            // The startup code fills and frees the stack in longwords.
            request.stack_size = Some(
                size.parse()
                    .ok()
                    .filter(|size| *size >= MIN_STACK_SIZE && size % 4 == 0)
                    .ok_or_else(|| format!("--stack needs a multiple of 4 that is at least {MIN_STACK_SIZE}, not {size}"))?,
            );
        } else if text == "-L" {
            request.search_paths.push(iterator.next().ok_or("-L needs a path")?);
        } else if let Some(path) = text.strip_prefix("-L") {
            request.search_paths.push(path.into());
        } else if text == "-l" {
            request.libraries.push(iterator.next().ok_or("-l needs a name")?);
        } else if let Some(name) = text.strip_prefix("-l") {
            request.libraries.push(name.into());
        } else if ignored_with_value(&text) {
            iterator.next();
        } else if !text.starts_with('-') {
            request.inputs.push(argument);
        }
    }
    Ok(request)
}

/// rustc switches to a response file when the command line gets too long.
fn expand_response_files(arguments: impl Iterator<Item = OsString>) -> Result<Vec<OsString>, String> {
    let mut expanded = Vec::new();
    for argument in arguments {
        match argument.to_str().and_then(|text| text.strip_prefix('@')) {
            Some(path) => {
                let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
                expanded.extend(text.lines().map(|line| OsString::from(line.trim_matches('"').replace("\\\"", "\"").replace("\\\\", "\\"))));
            }
            None => expanded.push(argument),
        }
    }
    Ok(expanded)
}

/// Linker script patterns for the input sections in `map`, an LLD map, that
/// need more than the eight-byte alignment of a Hunk allocation. Code stays
/// where it is: llvm-amiga-hunk rejects it. So does chip data.
fn over_aligned_inputs(map: &str) -> Result<Vec<String>, String> {
    let quoted = |text: &str| {
        if text.contains('"') {
            Err(format!("cannot name {text} in a linker script"))
        } else {
            Ok(format!("\"{text}\""))
        }
    };
    let mut output = "";
    let mut patterns = Vec::new();
    for line in map.lines() {
        // VMA, LMA, size and alignment in 33 columns, then an output section,
        // an input section eight columns in, or a symbol sixteen in.
        let Some((numbers, name)) = line.split_at_checked(33) else { continue };
        let Some(alignment) = numbers.split_ascii_whitespace().nth(3).and_then(|text| text.parse::<u64>().ok()) else {
            continue;
        };
        let Some(input) = name.strip_prefix("        ") else {
            output = name;
            continue;
        };
        if input.starts_with(' ') || alignment <= 8 || matches!(output, ".text" | ".chip" | ".aligned") {
            continue;
        }
        let (file, section) = input
            .strip_suffix(')')
            .and_then(|text| text.rsplit_once(":("))
            .ok_or_else(|| format!("unexpected linker map line: {line}"))?;
        let file = match file {
            // Sections that LLD merged: every input of that name.
            "<internal>" => "*".to_owned(),
            // The map names an archive member `archive(member)`, a script `archive:member`.
            _ => quoted(&match file.strip_suffix(')').and_then(|text| text.rsplit_once('(')) {
                Some((archive, member)) => format!("{archive}:{member}"),
                None => file.to_owned(),
            })?,
        };
        patterns.push(format!("{file}({})", quoted(section)?));
    }
    Ok(patterns)
}

fn run(program: &Path, arguments: &[&OsStr]) -> Result<(), String> {
    let status = Command::new(program).args(arguments).status().map_err(|error| {
        format!("cannot run {}: {error}", program.display())
    })?;
    if status.success() { Ok(()) } else { Err(format!("{} failed with {status}", program.display())) }
}

fn link(request: &LinkRequest) -> Result<(), String> {
    let output = PathBuf::from(request.output.as_ref().ok_or("missing -o")?);
    let llvm = PathBuf::from(env::var_os("NOVUS_LLVM_BIN").ok_or("set NOVUS_LLVM_BIN to packaged LLVM bin directory")?);
    for tool in ["clang", "llvm-mc", "ld.lld", "llvm-amiga-hunk"] {
        if !llvm.join(tool).is_file() { return Err(format!("{} is missing", llvm.join(tool).display())); }
    }
    let source = with_suffix(&output, ".crt0.s");
    let object = with_suffix(&output, ".crt0.o");
    let alib_source = with_suffix(&output, ".alib.s");
    let alib_object = with_suffix(&output, ".alib.o");
    let tls_source = with_suffix(&output, ".tls.c");
    let tls_object = with_suffix(&output, ".tls.o");
    let fpu_source = with_suffix(&output, ".float-fpu.s");
    let fpu_object = with_suffix(&output, ".float-fpu.o");
    let script = with_suffix(&output, ".amiga.ld");
    let map = with_suffix(&output, ".map");
    let elf = with_suffix(&output, ".elf");
    fs::write(&source, CRT0).map_err(|error| format!("{}: {error}", source.display()))?;
    fs::write(&alib_source, ALIB).map_err(|error| format!("{}: {error}", alib_source.display()))?;
    fs::write(&tls_source, TLS).map_err(|error| format!("{}: {error}", tls_source.display()))?;
    fs::write(&fpu_source, format!("{FPU_FLOAT}\n{INT_DIVIDE}")).map_err(|error| format!("{}: {error}", fpu_source.display()))?;

    let stack_size = format!("-defsym=STACK_SIZE={}", request.stack_size.unwrap_or(DEFAULT_STACK_SIZE));
    let mut assembler_args: Vec<&OsStr> =
        vec!["-triple=m68k".as_ref(), "-mcpu=M68000".as_ref(), "-filetype=obj".as_ref(), stack_size.as_ref()];
    if request.handler { assembler_args.push("-defsym=HANDLER_MODE=1".as_ref()); }
    assembler_args.extend(["-o".as_ref(), object.as_os_str(), source.as_os_str()]);
    let assembled = run(&llvm.join("llvm-mc"), &assembler_args);
    let linked = assembled.and_then(|()| {
        run(&llvm.join("llvm-mc"), &[
            "-triple=m68k".as_ref(), "-mcpu=M68000".as_ref(), "-filetype=obj".as_ref(),
            "-o".as_ref(), alib_object.as_os_str(), alib_source.as_os_str(),
        ])?;
        run(&llvm.join("clang"), &[
            "-target".as_ref(), "m68k-unknown-elf".as_ref(), "-mcpu=68020".as_ref(),
            "-ffreestanding".as_ref(), "-fno-builtin".as_ref(), "-fno-stack-protector".as_ref(),
            "-ffunction-sections".as_ref(), "-fdata-sections".as_ref(), "-O2".as_ref(),
            "-c".as_ref(), tls_source.as_os_str(), "-o".as_ref(), tls_object.as_os_str(),
        ])?;
        run(&llvm.join("llvm-mc"), &[
            "-triple=m68k".as_ref(), "-mcpu=M68020".as_ref(),
            "-mattr=+isa-68881".as_ref(), "-filetype=obj".as_ref(),
            "-o".as_ref(), fpu_object.as_os_str(), fpu_source.as_os_str(),
        ])?;
        let mut inputs: Vec<OsString> = vec![
            "-m".into(), "m68kelf".into(), "--emit-relocs".into(),
            "--gc-sections".into(), "--eh-frame-hdr".into(), "-T".into(), script.clone().into(),
            [OsStr::new("-Map="), map.as_os_str()].concat_os(),
            "-o".into(), elf.clone().into(), object.clone().into(), alib_object.clone().into(), tls_object.clone().into(), fpu_object.clone().into(),
        ];
        inputs.extend(request.search_paths.iter().map(|path| [OsStr::new("-L"), path].concat_os()));
        inputs.push("--start-group".into());
        inputs.extend(request.inputs.iter().cloned());
        for name in &request.libraries {
            if matches!(name.to_str(), Some("amiga" | "debug" | "ddebug")) {
                // NDK Hunk helper archives cannot enter an ELF link. If code
                // uses a helper, LLD reports the unresolved symbol by name.
                continue;
            } else {
                inputs.push([OsStr::new("-l"), name].concat_os());
            }
        }
        inputs.push("--end-group".into());
        // Data that needs more than the eight-byte alignment of a Hunk
        // allocation goes to a hunk of its own, so that startup moves only
        // that. Each link's map names what still needs moving: sections LLD
        // merged under one name show their other names once that one moves.
        let mut moved: Vec<String> = Vec::new();
        loop {
            let aligned = format!(".aligned 0x40000000 : {{ {} }}", moved.join(" "));
            fs::write(&script, LINKER_SCRIPT.replacen(ALIGNED_SECTION, &aligned, 1))
                .map_err(|error| format!("{}: {error}", script.display()))?;
            run(&llvm.join("ld.lld"), &inputs.iter().map(OsString::as_os_str).collect::<Vec<_>>())?;
            let text = fs::read_to_string(&map).map_err(|error| format!("{}: {error}", map.display()))?;
            let found: Vec<String> = over_aligned_inputs(&text)?.into_iter().filter(|pattern| !moved.contains(pattern)).collect();
            if found.is_empty() {
                break;
            }
            moved.extend(found);
        }
        run(&llvm.join("llvm-amiga-hunk"), &[elf.as_os_str(), output.as_os_str()])?;
        if let Some(destination) = env::var_os("NOVUS_SYMBOL_OUTPUT") {
            let symbols = with_suffix(&output, ".sym");
            fs::copy(&symbols, &destination).map_err(|error| {
                format!("{}: {error}", Path::new(&destination).display())
            })?;
            // The stack report goes wherever the symbols go.
            let report = Path::new(&destination).with_extension("stack");
            fs::copy(with_suffix(&output, ".stack"), &report)
                .map_err(|error| format!("{}: {error}", report.display()))?;
        }
        Ok(())
    });

    let _ = fs::remove_file(source);
    let _ = fs::remove_file(object);
    let _ = fs::remove_file(alib_source);
    let _ = fs::remove_file(alib_object);
    let _ = fs::remove_file(tls_source);
    let _ = fs::remove_file(tls_object);
    let _ = fs::remove_file(fpu_source);
    let _ = fs::remove_file(fpu_object);
    let _ = fs::remove_file(script);
    let _ = fs::remove_file(map);
    linked?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&output).map_err(|error| format!("{}: {error}", output.display()))?.permissions();
        permissions.set_mode(permissions.mode() | 0o111);
        fs::set_permissions(&output, permissions).map_err(|error| format!("{}: {error}", output.display()))?;
    }
    Ok(())
}

trait ConcatOs {
    fn concat_os(self) -> OsString;
}

impl ConcatOs for [&OsStr; 2] {
    fn concat_os(self) -> OsString {
        let mut joined = self[0].to_os_string();
        joined.push(self[1]);
        joined
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let result = match arguments.first().and_then(|command| command.to_str()) {
        Some("icon") => icon::run(&arguments[1..]),
        Some("symbolize") => symbols::run(&arguments[1..]),
        _ => expand_response_files(arguments.into_iter())
            .and_then(parse_arguments)
            .and_then(|request| link(&request)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("amiga-link: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn keeps_inputs_and_drops_gnu_only_flags() {
        let request = parse_arguments(arguments(&[
            "--as-needed", "-z", "noexecstack", "-L", "lib", "-Lother", "a.o", "b.rlib", "-lfoo", "--gc-sections", "-o", "app",
        ]))
        .unwrap();
        assert_eq!(request.output, Some("app".into()));
        assert_eq!(request.search_paths, arguments(&["lib", "other"]));
        assert_eq!(request.libraries, arguments(&["foo"]));
        assert_eq!(request.inputs, arguments(&["a.o", "b.rlib"]));
    }

    #[test]
    fn missing_output_value_is_an_error() {
        assert!(parse_arguments(arguments(&["-o"])).is_err());
    }

    #[test]
    fn stack_link_arg_sets_the_main_stack() {
        let request = parse_arguments(arguments(&["--stack=524288", "-o", "app"])).unwrap();
        assert_eq!(request.stack_size, Some(524_288));
        for bad in ["--stack=4096", "--stack=65537", "--stack=big"] {
            assert!(parse_arguments(arguments(&[bad])).is_err(), "{bad}");
        }
    }

    #[test]
    fn handler_link_arg_selects_handler_startup() {
        let request = parse_arguments(arguments(&["--handler", "-o", "handler"])).unwrap();
        assert!(request.handler);
    }

    #[test]
    fn script_has_one_aligned_section() {
        assert_eq!(LINKER_SCRIPT.matches(ALIGNED_SECTION).count(), 1);
    }

    #[test]
    fn map_names_over_aligned_inputs_as_script_patterns() {
        // LLD's map columns for a 32-bit target.
        let line = |align: u32, text: &str| format!("{:8x} {:8x} {:8x} {align:5} {text}\n", 0, 0, 16);
        let map = [
            "     VMA      LMA     Size Align Out     In      Symbol\n".to_owned(),
            line(4, ".text"),
            line(16, "        /o/main.o:(.text.f)"),
            line(16, ".rodata"),
            line(16, "        <internal>:(.rodata.cst32)"),
            line(8, "        /o/main.o:(.rodata.a)"),
            line(16, "        /o/main.o:(.rodata.b)"),
            line(16, "        /o/lib.rlib(lib-1.o):(.rodata..Lanon.f.1)"),
            line(1, "                table"),
            line(1, ". = ALIGN(4)"),
            line(64, ".bss"),
            line(64, "        /o/main.o:(.bss.page)"),
            line(16, ".chip"),
            line(16, "        /o/main.o:(.chip.sprite)"),
        ]
        .concat();
        assert_eq!(
            over_aligned_inputs(&map).unwrap(),
            [
                "*(\".rodata.cst32\")",
                "\"/o/main.o\"(\".rodata.b\")",
                "\"/o/lib.rlib:lib-1.o\"(\".rodata..Lanon.f.1\")",
                "\"/o/main.o\"(\".bss.page\")",
            ]
        );
        assert!(over_aligned_inputs(&line(16, "        /o/\"quoted\".o:(.rodata.c)")).is_err());
    }

    #[test]
    fn hardware_divides_skip_the_68060() {
        // The 68060 traps the 64/32 divide: startup records AFF_68060, and
        // each routine checks that record before its first divu.l.
        assert!(CRT0.contains("move.b  %d0,__amiga_no_divide64"));
        for routine in INT_DIVIDE.split(".globl").skip(1) {
            let check = routine.find("move.b __amiga_no_divide64,%d0").expect("no 68060 check");
            assert!(check < routine.find("divu.l").expect("no divide"), "{routine}");
        }
    }
}
