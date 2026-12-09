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
    let elf = with_suffix(&output, ".elf");
    fs::write(&source, CRT0).map_err(|error| format!("{}: {error}", source.display()))?;
    fs::write(&alib_source, ALIB).map_err(|error| format!("{}: {error}", alib_source.display()))?;
    fs::write(&tls_source, TLS).map_err(|error| format!("{}: {error}", tls_source.display()))?;
    fs::write(&fpu_source, format!("{FPU_FLOAT}\n{INT_DIVIDE}")).map_err(|error| format!("{}: {error}", fpu_source.display()))?;
    fs::write(&script, LINKER_SCRIPT).map_err(|error| format!("{}: {error}", script.display()))?;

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
        run(&llvm.join("ld.lld"), &inputs.iter().map(OsString::as_os_str).collect::<Vec<_>>())?;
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
