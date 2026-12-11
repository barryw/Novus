//! Starts `launchapp` from a Shell and through the Workbench startup protocol.
//! Usage: launchprobe <root> <result-file> [workbench]
//!        launchprobe <icon-path> open
//! <root> must contain tool/launchapp, tool/beside.txt, and project/my note.txt.
//! `workbench` also reads their icons and opens the project through a running Workbench.
//! It needs a full AmigaOS install: icon.library does not open on the ROM-only test boot.

use amiga::sys::{dos, exec, icon, intuition, types as t, wb};
use std::ffi::{CStr, CString};
use std::mem::{size_of, zeroed};
use std::ptr::null;
use std::{env, fs, process};

const REPORT: &str = "RAM:launch-report.txt";
const CLI_OUTPUT: &str = "RAM:launch-cli.txt";
const CONSOLE_OUTPUT: &str = "RAM:launch-console.txt";
const VICTIM: &str = "RAM:launch-victim.txt";
const DOT_ROOT: &str = "RAM:launch-dots";
const CRASH_EXIT_CODE: t::LONG = 20;
const CRASH_WINDOW: &CStr = c"crashapp window";
/// The first description is what a real 68020 reports. Miggy1200's CPU core does not
/// raise an address error on an odd jump, so it reaches the test's trap pad instead.
const CRASHES: [(&str, &[&str]); 3] = [
    ("illegal", &["illegal instruction"]),
    ("divide", &["division by zero"]),
    ("odd", &["address error", "illegal instruction", "line-F"]),
];
const CLI_EXIT_CODE: t::LONG = 7;
const PROJECT_NAME: &str = "my note.txt";
const WORKBENCH_POLLS: u32 = 60;
const TICKS_PER_POLL: t::LONG = 25;

fn c_string(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|_| format!("path contains NUL: {text}"))
}

fn tag(id: u32, data: u32) -> t::TagItem {
    t::TagItem { ti_Tag: id, ti_Data: data }
}

struct Lock {
    dos: dos::Base,
    raw: t::BPTR,
}

impl Lock {
    fn new(dos: dos::Base, path: &str) -> Result<Self, String> {
        let name = c_string(path)?;
        // SAFETY: name is NUL-terminated and dos is open.
        let raw = unsafe { dos::Lock(dos, name.as_ptr().cast(), t::SHARED_LOCK) };
        if raw.is_null() { Err(format!("cannot lock {path}")) } else { Ok(Self { dos, raw }) }
    }

    fn name(&self) -> Result<String, String> {
        let mut buffer = [0u8; 512];
        // SAFETY: the lock is live and the buffer length is correct.
        let found = unsafe { dos::NameFromLock(self.dos, self.raw, buffer.as_mut_ptr(), buffer.len() as t::LONG) };
        if found == 0 {
            return Err(String::from("NameFromLock failed"));
        }
        let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
        Ok(buffer[..end].iter().map(|&byte| char::from(byte)).collect())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the lock and releases it once.
        unsafe { dos::UnLock(self.dos, self.raw) };
    }
}

fn check_shell(dos_base: dos::Base, root: &str) -> Result<(), String> {
    let command = c_string(&format!("{root}/tool/launchapp one \"two words\""))?;
    let output_name = c_string(CLI_OUTPUT)?;
    // SAFETY: names are NUL-terminated, tags are terminated, and the handle is closed once.
    let code = unsafe {
        let output = dos::Open(dos_base, output_name.as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        if output.is_null() {
            return Err(String::from("cannot open Shell output file"));
        }
        let tags = [tag(t::SYS_Output, output.0 as u32), tag(t::TAG_DONE, 0)];
        let code = dos::SystemTagList(dos_base, command.as_ptr().cast(), tags.as_ptr());
        dos::Close(dos_base, output);
        code
    };
    if code != CLI_EXIT_CODE {
        return Err(format!("Shell exit code {code}"));
    }
    let printed = fs::read_to_string(CLI_OUTPUT).map_err(|error| format!("Shell output: {error}"))?;
    if printed != "one|two words\n" {
        return Err(format!("Shell output {printed:?}"));
    }
    Ok(())
}

struct WorkbenchLaunch<'a> {
    tool: &'a Lock,
    program: &'a str,
    project: &'a Lock,
    project_name: &'a str,
    tool_window: Option<&'a str>,
    output: t::BPTR,
}

/// Sends the same message Workbench sends, then waits for the program's reply.
fn start_from_workbench(exec_base: exec::Base, dos_base: dos::Base, launch: &WorkbenchLaunch<'_>) -> Result<(), String> {
    let WorkbenchLaunch { tool, project, .. } = *launch;
    let program = c_string(launch.program)?;
    let note = c_string(launch.project_name)?;
    let tool_window = launch.tool_window.map(c_string).transpose()?;
    // The current directory is changed only through the SDK, which puts it
    // back however the probe ends: it runs in the Shell's process.
    let library = amiga::sys::Dos::open(37).map_err(|error| error.to_string())?;
    // SAFETY: every pointer stays live until the reply arrives. The program replies
    // under Forbid, so its segment is not running when it is unloaded. The tool's
    // lock is borrowed while it is current; `tool` owns it.
    unsafe {
        let segment = library
            .CurrentDir(&dos::Lock::borrowed(&library, tool.raw), || dos::LoadSeg(dos_base, program.as_ptr().cast()))
            .unwrap_or(t::BPTR::NULL);
        if segment.is_null() {
            return Err(String::from("cannot load launchapp"));
        }
        let reply = exec::CreateMsgPort(exec_base);
        if reply.is_null() {
            dos::UnLoadSeg(dos_base, segment);
            return Err(String::from("cannot create reply port"));
        }

        let tags = [
            tag(t::NP_Seglist, segment.0 as u32),
            tag(t::NP_FreeSeglist, 0),
            tag(t::NP_Name, program.as_ptr() as u32),
            tag(t::NP_StackSize, 8192),
            tag(t::NP_Cli, 0),
            tag(t::NP_Input, 0),
            tag(t::NP_CloseInput, 0),
            tag(t::NP_Output, launch.output.0 as u32),
            tag(t::NP_CloseOutput, 0),
            tag(t::NP_CurrentDir, 0),
            tag(t::NP_HomeDir, 0),
            tag(t::TAG_DONE, 0),
        ];
        let child = dos::CreateNewProc(dos_base, tags.as_ptr());
        if child.is_null() {
            exec::DeleteMsgPort(exec_base, reply);
            dos::UnLoadSeg(dos_base, segment);
            return Err(String::from("cannot create process"));
        }

        let mut arguments = [
            t::WBArg { wa_Lock: tool.raw, wa_Name: program.as_ptr() as t::STRPTR },
            t::WBArg { wa_Lock: project.raw, wa_Name: note.as_ptr() as t::STRPTR },
        ];
        let mut startup: t::WBStartup = zeroed();
        startup.sm_Message.mn_Node.ln_Type = t::NT_MESSAGE as t::UBYTE;
        startup.sm_Message.mn_ReplyPort = reply;
        startup.sm_Message.mn_Length = size_of::<t::WBStartup>() as t::UWORD;
        startup.sm_Process = &raw mut (*child).pr_MsgPort;
        startup.sm_Segment = segment;
        startup.sm_NumArgs = arguments.len() as t::LONG;
        startup.sm_ArgList = arguments.as_mut_ptr();
        if let Some(window) = &tool_window {
            startup.sm_ToolWindow = window.as_ptr() as t::STRPTR;
        }

        exec::PutMsg(exec_base, startup.sm_Process, (&raw mut startup).cast());
        exec::WaitPort(exec_base, reply);
        exec::GetMsg(exec_base, reply);
        exec::DeleteMsgPort(exec_base, reply);
        dos::UnLoadSeg(dos_base, segment);
    }
    Ok(())
}

fn expected_report(tool: &Lock, project: &Lock) -> Result<String, String> {
    let tool_name = tool.name()?;
    let project_name = project.name()?;
    Ok(format!(
        "cwd={tool_name}\nexe={tool_name}/launchapp\nbeside=beside data\nargs=2\nproject={project_name}/{PROJECT_NAME}\nnote=project data\n"
    ))
}

fn check_workbench(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    let tool = Lock::new(dos_base, &format!("{root}/tool"))?;
    let project = Lock::new(dos_base, &format!("{root}/project"))?;
    let _ = fs::remove_file(REPORT);
    let launch = WorkbenchLaunch {
        tool: &tool,
        program: "launchapp",
        project: &project,
        project_name: PROJECT_NAME,
        tool_window: None,
        output: t::BPTR::NULL,
    };
    start_from_workbench(exec_base, dos_base, &launch)?;

    let actual = fs::read_to_string(REPORT).map_err(|error| format!("Workbench report: {error}"))?;
    let expected = expected_report(&tool, &project)?;
    if actual == expected { Ok(()) } else { Err(format!("Workbench report {actual:?}, expected {expected:?}")) }
}

fn raw_write(dos_base: dos::Base, path: &str, text: &str) -> Result<(), String> {
    let name = c_string(path)?;
    // SAFETY: the name and text are valid, and the handle is closed once.
    unsafe {
        let file = dos::Open(dos_base, name.as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        if file.is_null() {
            return Err(format!("cannot create {path}"));
        }
        let written = dos::Write(dos_base, file, text.as_ptr().cast(), text.len() as t::LONG);
        dos::Close(dos_base, file);
        if written == text.len() as t::LONG { Ok(()) } else { Err(format!("cannot write {path}")) }
    }
}

fn raw_create_dir(dos_base: dos::Base, path: &str) -> Result<(), String> {
    let name = c_string(path)?;
    // SAFETY: the name is NUL-terminated, and CreateDir's lock is released once.
    unsafe {
        let lock = dos::CreateDir(dos_base, name.as_ptr().cast());
        if lock.is_null() {
            return Err(format!("cannot create {path}"));
        }
        dos::UnLock(dos_base, lock);
    }
    Ok(())
}

/// An icon's tool window must never name a file the program then truncates.
fn check_tool_window_is_not_a_file(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    fs::write(VICTIM, "keep").map_err(|error| format!("victim: {error}"))?;
    let captured = captured_launch(exec_base, dos_base, root, "print", Some(VICTIM));
    let victim = fs::read_to_string(VICTIM).map_err(|error| format!("victim: {error}"));
    let _ = fs::remove_file(VICTIM);
    if victim? != "keep" {
        return Err(String::from("tool window overwrote a file"));
    }
    let captured = captured?;
    if captured.contains("crashapp running") { Ok(()) } else { Err(format!("capture {captured:?}")) }
}

fn run_from_dot_drawer(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<String, String> {
    raw_create_dir(dos_base, DOT_ROOT)?;
    raw_create_dir(dos_base, &format!("{DOT_ROOT}/a"))?;
    raw_create_dir(dos_base, &format!("{DOT_ROOT}/a/.."))?;
    raw_write(dos_base, &format!("{DOT_ROOT}/a/../{PROJECT_NAME}"), "real")?;
    raw_write(dos_base, &format!("{DOT_ROOT}/{PROJECT_NAME}"), "decoy")?;
    let tool = Lock::new(dos_base, &format!("{root}/tool"))?;
    let project = Lock::new(dos_base, &format!("{DOT_ROOT}/a/.."))?;
    let _ = fs::remove_file(REPORT);
    let launch = WorkbenchLaunch {
        tool: &tool,
        program: "launchapp",
        project: &project,
        project_name: PROJECT_NAME,
        tool_window: None,
        output: t::BPTR::NULL,
    };
    start_from_workbench(exec_base, dos_base, &launch)?;
    fs::read_to_string(REPORT).map_err(|error| format!("dot drawer report: {error}"))
}

/// In AmigaDOS `..` is an ordinary name, so an argument must not resolve as Rust's parent.
fn check_dot_drawer_fails_closed(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    let report = run_from_dot_drawer(exec_base, dos_base, root);
    for path in [
        format!("{DOT_ROOT}/a/../{PROJECT_NAME}"),
        format!("{DOT_ROOT}/a/.."),
        format!("{DOT_ROOT}/a"),
        format!("{DOT_ROOT}/{PROJECT_NAME}"),
        String::from(DOT_ROOT),
    ] {
        let name = c_string(&path)?;
        // SAFETY: the name is NUL-terminated. A missing object is harmless here.
        unsafe { dos::DeleteFile(dos_base, name.as_ptr().cast()) };
    }
    let report = report?;
    if report.contains("note=ERROR") { Ok(()) } else { Err(format!("dot drawer report {report:?}")) }
}

/// Runs `crashapp` from Workbench with a launcher-supplied output stream.
fn captured_launch(
    exec_base: exec::Base,
    dos_base: dos::Base,
    root: &str,
    mode: &str,
    tool_window: Option<&str>,
) -> Result<String, String> {
    let tool = Lock::new(dos_base, &format!("{root}/tool"))?;
    let project = Lock::new(dos_base, &format!("{root}/project"))?;
    let capture_name = c_string(CONSOLE_OUTPUT)?;
    // SAFETY: the name is NUL-terminated, and the handle is closed after the program exits.
    let capture = unsafe { dos::Open(dos_base, capture_name.as_ptr().cast(), t::MODE_NEWFILE as t::LONG) };
    if capture.is_null() {
        return Err(String::from("cannot open console capture"));
    }
    let launch = WorkbenchLaunch {
        tool: &tool,
        program: "crashapp",
        project: &project,
        project_name: mode,
        tool_window,
        output: capture,
    };
    let started = start_from_workbench(exec_base, dos_base, &launch);
    // SAFETY: opened above, and the program has exited.
    unsafe { dos::Close(dos_base, capture) };
    started?;
    fs::read_to_string(CONSOLE_OUTPUT).map_err(|error| format!("{mode} console: {error}"))
}

fn crash_output(exec_base: exec::Base, dos_base: dos::Base, root: &str, mode: &str) -> Result<String, String> {
    captured_launch(exec_base, dos_base, root, mode, None)
}

fn shell_crash(dos_base: dos::Base, root: &str, mode: &str) -> Result<(t::LONG, String), String> {
    let command = c_string(&format!("{root}/tool/crashapp {mode}"))?;
    let output_name = c_string(CONSOLE_OUTPUT)?;
    // SAFETY: names are NUL-terminated, tags are terminated, and the handle is closed once.
    let code = unsafe {
        let output = dos::Open(dos_base, output_name.as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        if output.is_null() {
            return Err(String::from("cannot open crash output file"));
        }
        let tags = [tag(t::SYS_Output, output.0 as u32), tag(t::SYS_Error, output.0 as u32), tag(t::TAG_DONE, 0)];
        let code = dos::SystemTagList(dos_base, command.as_ptr().cast(), tags.as_ptr());
        dos::Close(dos_base, output);
        code
    };
    let output = fs::read_to_string(CONSOLE_OUTPUT).map_err(|error| format!("{mode} Shell output: {error}"))?;
    Ok((code, output))
}

fn check_report(mode: &str, descriptions: &[&str], report: &str) -> Result<(), String> {
    if !descriptions.iter().any(|description| report.contains(description)) {
        return Err(format!("{mode} report lacks {descriptions:?}: {report:?}"));
    }
    for expected in ["crashapp running", "crashed", "PC $", "hunk 0+$", "D0 $", "A7 $"] {
        if !report.contains(expected) {
            return Err(format!("{mode} report lacks {expected:?}: {report:?}"));
        }
    }
    Ok(())
}

/// Saves the illegal-instruction report so the host can check its symbols.
fn check_crash_reports(
    exec_base: exec::Base,
    dos_base: dos::Base,
    root: &str,
    log: &str,
    exact_cpu: bool,
) -> Result<(), String> {
    // Without the handler, the crashes below would stop the whole machine.
    let workbench = crash_output(exec_base, dos_base, root, "handler")?;
    let (_, shell) = shell_crash(dos_base, root, "handler")?;
    for output in [&workbench, &shell] {
        if !output.contains("trap handler installed") {
            return Err(format!("not crashing without a trap handler: {output:?}"));
        }
    }
    for (mode, descriptions) in CRASHES {
        let description = if exact_cpu { &descriptions[..1] } else { descriptions };
        let report = crash_output(exec_base, dos_base, root, mode)?;
        check_report(mode, description, &report)?;
        if mode == "illegal" {
            fs::write(log, &report).map_err(|error| format!("crash log: {error}"))?;
        }
        let (code, report) = shell_crash(dos_base, root, mode)?;
        if code != CRASH_EXIT_CODE {
            return Err(format!("{mode} Shell exit code {code}"));
        }
        check_report(mode, description, &report)?;
    }
    let (code, output) = shell_crash(dos_base, root, "panic")?;
    if code != CRASH_EXIT_CODE || !output.contains("deliberate panic") {
        return Err(format!("panic Shell exit code {code}: {output:?}"));
    }
    Ok(())
}

fn crash_window_is_open(base: intuition::Base) -> bool {
    // SAFETY: IntuitionBase is locked while its screen and window lists are walked.
    unsafe {
        let lock = intuition::LockIBase(base, 0);
        let mut found = false;
        let mut screen = (*base).FirstScreen;
        while !screen.is_null() && !found {
            let mut window = (*screen).FirstWindow;
            while !window.is_null() && !found {
                let title = (*window).Title;
                found = !title.is_null() && CStr::from_ptr(title.cast()) == CRASH_WINDOW;
                window = (*window).NextWindow;
            }
            screen = (*screen).NextScreen;
        }
        intuition::UnlockIBase(base, lock);
        found
    }
}

fn check_window_cleanup(exec_base: exec::Base, dos_base: dos::Base, root: &str, base: intuition::Base) -> Result<(), String> {
    // SAFETY: the probe holds intuition.library open for this whole check.
    let open_count = || unsafe { (*base).LibNode.lib_OpenCnt };
    let before = open_count();
    for mode in ["window-panic", "window-crash"] {
        let output = crash_output(exec_base, dos_base, root, mode)?;
        if !output.contains("window open") {
            return Err(format!("{mode} did not open its window: {output:?}"));
        }
        if crash_window_is_open(base) {
            return Err(format!("{mode} left its window open"));
        }
        if open_count() != before {
            return Err(format!("{mode} left intuition.library open: {before} -> {}", open_count()));
        }
    }
    Ok(())
}

fn check_failure_cleanup(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    let overflow = crash_output(exec_base, dos_base, root, "overflow")?;
    if !overflow.contains("Stack overflow") {
        return Err(format!("overflow console {overflow:?}"));
    }
    // SAFETY: the name is NUL-terminated and the library is closed below.
    let library = unsafe { exec::OpenLibrary(exec_base, intuition::NAME.as_ptr().cast(), 37) };
    if library.is_null() {
        return Err(String::from("cannot open intuition.library"));
    }
    let result = check_window_cleanup(exec_base, dos_base, root, library as intuition::Base);
    // SAFETY: opened above and no longer used.
    unsafe { exec::CloseLibrary(exec_base, library) };
    result
}

fn check_workbench_console(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    let printed = crash_output(exec_base, dos_base, root, "print")?;
    if !printed.contains("crashapp running") {
        return Err(format!("print console {printed:?}"));
    }
    let panicked = crash_output(exec_base, dos_base, root, "panic")?;
    for expected in ["crashapp running", "panicked at", "crashapp/src/main.rs", "deliberate panic"] {
        if !panicked.contains(expected) {
            return Err(format!("panic console lacks {expected:?}: {panicked:?}"));
        }
    }
    Ok(())
}

/// Asks a running Workbench to open an icon, as a double-click does.
fn open_workbench_object(exec_base: exec::Base, path: &str) -> Result<(), String> {
    let name = c_string(path)?;
    // SAFETY: the name is NUL-terminated, a null tag list is allowed, and the library is closed once.
    let opened = unsafe {
        let library = exec::OpenLibrary(exec_base, wb::NAME.as_ptr().cast(), 44);
        if library.is_null() {
            return Err(String::from("cannot open workbench.library 44"));
        }
        let opened = wb::OpenWorkbenchObjectA(library as wb::Base, name.as_ptr().cast(), null());
        exec::CloseLibrary(exec_base, library);
        opened
    };
    if opened == 0 { Err(format!("Workbench could not open {path}")) } else { Ok(()) }
}

/// Opens the project icon through Workbench, which starts its default tool.
fn check_real_workbench(exec_base: exec::Base, dos_base: dos::Base, root: &str) -> Result<(), String> {
    let tool = Lock::new(dos_base, &format!("{root}/tool"))?;
    let project = Lock::new(dos_base, &format!("{root}/project"))?;
    let expected = expected_report(&tool, &project)?;
    let _ = fs::remove_file(REPORT);
    open_workbench_object(exec_base, &format!("{root}/project/{PROJECT_NAME}"))?;
    for _ in 0..WORKBENCH_POLLS {
        if fs::read_to_string(REPORT).is_ok_and(|actual| actual == expected) {
            return Ok(());
        }
        // SAFETY: dos is open.
        unsafe { dos::Delay(dos_base, TICKS_PER_POLL) };
    }
    Err(format!("real Workbench report {:?}, expected {expected:?}", fs::read_to_string(REPORT).ok()))
}

fn read_icon(base: icon::Base, path: &str) -> Result<(u32, Option<String>), String> {
    let name = c_string(path)?;
    // SAFETY: the name is NUL-terminated, and the object is freed after its fields are copied.
    unsafe {
        let object = icon::GetDiskObject(base, name.as_ptr().cast());
        if object.is_null() {
            return Err(format!("cannot read icon {path}"));
        }
        let kind = u32::from((*object).do_Type);
        let tool = (*object).do_DefaultTool;
        let tool = (!tool.is_null()).then(|| CStr::from_ptr(tool.cast()).to_string_lossy().into_owned());
        icon::FreeDiskObject(base, object);
        Ok((kind, tool))
    }
}

fn check_icons(exec_base: exec::Base, root: &str) -> Result<(), String> {
    // SAFETY: the name is NUL-terminated and the library is closed below.
    let library = unsafe { exec::OpenLibrary(exec_base, icon::NAME.as_ptr().cast(), 37) };
    if library.is_null() {
        return Err(String::from("cannot open icon.library"));
    }
    let base = library as icon::Base;
    let tool_path = format!("{root}/tool/launchapp");
    let tool = read_icon(base, &tool_path);
    let project = read_icon(base, &format!("{root}/project/{PROJECT_NAME}"));
    // SAFETY: opened above and no longer used.
    unsafe { exec::CloseLibrary(exec_base, library) };

    let tool = tool?;
    if tool.0 != t::WBTOOL {
        return Err(format!("tool icon type {}", tool.0));
    }
    let project = project?;
    if project.0 != t::WBPROJECT || project.1.as_deref() != Some(tool_path.as_str()) {
        return Err(format!("project icon {project:?}"));
    }
    Ok(())
}

fn main() {
    let arguments: Vec<String> = env::args().collect();
    let (root, result_file, real_workbench, exe_only) = match arguments.as_slice() {
        [_, path, mode] if mode == "open" => {
            if let Err(reason) = open_workbench_object(amiga::sys::exec_base(), path) {
                eprintln!("{reason}");
                process::exit(20);
            }
            return;
        }
        [_, root, result_file] => (root, result_file, false, false),
        [_, root, result_file, mode] if mode == "workbench" => (root, result_file, true, false),
        [_, root, result_file, mode] if mode == "exe" => (root, result_file, false, true),
        _ => {
            eprintln!("usage: launchprobe <root> <result-file> [workbench|exe]");
            process::exit(20);
        }
    };

    let exec_base = amiga::sys::exec_base();
    // SAFETY: the name is NUL-terminated and the library is closed below.
    let library = unsafe { exec::OpenLibrary(exec_base, dos::NAME.as_ptr().cast(), 37) };
    if library.is_null() {
        eprintln!("cannot open dos.library");
        process::exit(20);
    }
    let dos_base = library as dos::Base;

    // A missing volume must fail the test instead of waiting on a requester.
    // The SDK puts the Shell's setting back however the probe ends.
    let checks = amiga::sys::dos::without_requesters(|| {
        let mut checks = if exe_only {
            vec![check_workbench(exec_base, dos_base, root)]
        } else {
            vec![
                check_shell(dos_base, root),
                check_workbench(exec_base, dos_base, root),
                check_tool_window_is_not_a_file(exec_base, dos_base, root),
                check_dot_drawer_fails_closed(exec_base, dos_base, root),
                check_workbench_console(exec_base, dos_base, root),
                check_crash_reports(exec_base, dos_base, root, &format!("{result_file}.crash"), !real_workbench)
                    .and_then(|()| check_failure_cleanup(exec_base, dos_base, root)),
            ]
        };
        if real_workbench {
            checks.push(check_icons(exec_base, root));
            checks.push(check_real_workbench(exec_base, dos_base, root));
        }
        checks
    });
    // SAFETY: the library was opened above and is no longer used.
    unsafe { exec::CloseLibrary(exec_base, library) };

    let failures: Vec<String> = checks.into_iter().filter_map(Result::err).collect();
    let line = if !failures.is_empty() {
        format!("FAIL {}\n", failures.join("; "))
    } else if real_workbench {
        String::from("PASS Shell, Workbench protocol, icons, real Workbench\n")
    } else if exe_only {
        String::from("PASS Workbench current_exe\n")
    } else {
        String::from("PASS Shell and Workbench protocol\n")
    };
    print!("{line}");
    let written = fs::write(result_file, &line);
    if !failures.is_empty() || written.is_err() {
        process::exit(20);
    }
}
