use super::env::{CommandEnv, CommandEnvs, CommandResolvedEnvs};
pub use crate::ffi::OsString as EnvKey;
use crate::ffi::{OsStr, OsString};
use crate::num::NonZero;
use crate::path::Path;
#[cfg(target_os = "amigaos")]
use crate::path::PathBuf;
use crate::process::StdioPipes;
use crate::sys::fs::File;
#[cfg(target_os = "amigaos")]
use crate::sys::fs::OpenOptions;
use crate::sys::unsupported;
#[cfg(target_os = "amigaos")]
use crate::sys::pal::held::{self, Held};
#[cfg(target_os = "amigaos")]
use crate::sys::pal::syscall::{self as sys, addr};
#[cfg(target_os = "amigaos")]
use crate::sys::pal::{RETURN_FAIL, SHARED_LOCK, to_native};
#[cfg(target_os = "amigaos")]
use crate::sync::atomic::{AtomicI32, AtomicU32, Ordering};
#[cfg(target_os = "amigaos")]
use crate::sys::sync::{futex_wait, futex_wake_all};
use crate::{fmt, io};
#[cfg(target_os = "amigaos")]
use crate::{env, fs, mem};

////////////////////////////////////////////////////////////////////////////////
// Command
////////////////////////////////////////////////////////////////////////////////

pub struct Command {
    program: OsString,
    args: Vec<OsString>,
    env: CommandEnv,

    cwd: Option<OsString>,
    stdin: Option<Stdio>,
    stdout: Option<Stdio>,
    stderr: Option<Stdio>,
}

#[derive(Debug)]
pub enum Stdio {
    Inherit,
    Null,
    MakePipe,
    ParentStdout,
    ParentStderr,
    #[allow(dead_code)] // This variant exists only for the Debug impl
    InheritFile(File),
    #[cfg(target_os = "amigaos")]
    InheritPipe(ChildPipe),
}

impl Command {
    pub fn new(program: &OsStr) -> Command {
        Command {
            program: program.to_owned(),
            args: vec![program.to_owned()],
            env: Default::default(),
            cwd: None,
            stdin: None,
            stdout: None,
            stderr: None,
        }
    }

    pub fn arg(&mut self, arg: &OsStr) {
        self.args.push(arg.to_owned());
    }

    pub fn env_mut(&mut self) -> &mut CommandEnv {
        &mut self.env
    }

    pub fn cwd(&mut self, dir: &OsStr) {
        self.cwd = Some(dir.to_owned());
    }

    pub fn stdin(&mut self, stdin: Stdio) {
        self.stdin = Some(stdin);
    }

    pub fn stdout(&mut self, stdout: Stdio) {
        self.stdout = Some(stdout);
    }

    pub fn stderr(&mut self, stderr: Stdio) {
        self.stderr = Some(stderr);
    }

    pub fn get_program(&self) -> &OsStr {
        &self.program
    }

    pub fn get_args(&self) -> CommandArgs<'_> {
        let mut iter = self.args.iter();
        iter.next();
        CommandArgs { iter }
    }

    pub fn get_envs(&self) -> CommandEnvs<'_> {
        self.env.iter()
    }

    pub fn get_env_clear(&self) -> bool {
        self.env.does_clear()
    }

    pub fn get_resolved_envs(&self) -> CommandResolvedEnvs {
        CommandResolvedEnvs::new(self.env.capture())
    }

    pub fn get_current_dir(&self) -> Option<&Path> {
        self.cwd.as_ref().map(|cs| Path::new(cs))
    }

    #[cfg(not(target_os = "amigaos"))]
    pub fn spawn(&mut self, _default: Stdio, _needs_stdin: bool) -> io::Result<(Process, StdioPipes)> {
        unsupported()
    }

    #[cfg(target_os = "amigaos")]
    pub fn spawn(&mut self, default: Stdio, _needs_stdin: bool) -> io::Result<(Process, StdioPipes)> {
        if !crate::sys::thread::is_dos_process() {
            return Err(io::const_error!(io::ErrorKind::Unsupported, "AmigaDOS process launch requires a DOS process"));
        }
        // A child starts with the program's local variables and aliases, which
        // it sets itself before the command runs: the OS's copy that fails
        // loses the child (toolchain/OS_DEFECTS.md). Removal deletes the
        // child's variable; clearing starts it with none. Global `ENV:`
        // variables are files shared by every process and stay visible.
        let clear = self.env.does_clear();
        let inherit = if clear { None } else { crate::sys::env::inherited() };
        let mut variables = if clear { Vec::new() } else { crate::sys::env::for_child()? };
        for (key, value) in self.env.iter() {
            let name = crate::sys::env::native_var_name(key)?;
            match value {
                Some(value) => variables.push((name, Some(to_native(value)?))),
                None if !clear => variables.push((name, None)),
                None => {}
            }
        }
        ensure_child_shutdown_hook()?;

        let mut arguments = Vec::new();
        for arg in &self.args[1..] {
            append_shell_arg(&mut arguments, arg)?;
            arguments.push(b' ');
        }
        arguments.push(b'\n');
        arguments.push(0);

        // LoadSeg runs in the parent, before NP_CurrentDir takes effect in the child.
        let program = if let Some(dir) = &self.cwd {
            to_native(Path::new(dir).join(&self.program).as_os_str())?
        } else {
            to_native(&self.program)?
        };
        let basename = program[..program.len() - 1]
            .rsplit(|&byte| byte == b'/' || byte == b':')
            .next()
            .unwrap_or(&[]);
        if basename.is_empty() || basename.len() > 104 {
            return Err(io::const_error!(io::ErrorKind::InvalidInput, "invalid AmigaDOS command name"));
        }
        let mut command_name = basename.to_vec();
        command_name.push(0);
        let bare = to_native(&self.program)?;
        let is_bare = !bare[..bare.len() - 1].contains(&b':') &&
            !bare[..bare.len() - 1].contains(&b'/');
        // Made before anything is loaded, so that what is loaded is listed at once.
        let mut launch = Box::new(Launch { program: Held::new(), home: Held::new(), directory: Held::new() });
        let (segment, home_dir, resident) = if is_bare {
            if let Some((segment, resident)) = find_resident(&bare) {
                (segment, 0, resident)
            } else {
                match load_program(&program) {
                    Ok((segment, home_dir)) => (segment, home_dir, 0),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        let changed = self.env.iter()
                            .find(|(key, _)| key.as_encoded_bytes().eq_ignore_ascii_case(b"PATH"));
                        let explicit = changed.and_then(|(_, value)| value);
                        // A removed or cleared PATH is not searched.
                        let inherited = if changed.is_none() && !clear { env::var_os("PATH") } else { None };
                        let (segment, home_dir) = if let Some(paths) = explicit.or(inherited.as_deref()) {
                            search_command_override(&self.program, paths, self.cwd.as_deref())?
                        } else {
                            search_command_path(&bare)?
                        };
                        (segment, home_dir, 0)
                    }
                    Err(error) => return Err(error),
                }
            }
        } else {
            let (segment, home_dir) = load_program(&program)?;
            (segment, home_dir, 0)
        };
        // SAFETY: the launch is boxed, so its nodes stay where they are.
        unsafe {
            if resident != 0 {
                launch.program.list(resident, release_resident);
            } else {
                launch.program.list(segment, held::unload_seg);
                launch.home.list(home_dir, held::unlock);
            }
        }
        self.spawn_segment(segment, &arguments, &command_name, home_dir, resident, &default, inherit, variables, &mut launch)
    }

    #[cfg(target_os = "amigaos")]
    fn spawn_segment(&self, segment: u32, arguments: &[u8], command_name: &[u8], home_dir: u32, resident: u32, default: &Stdio, inherit: Option<usize>, variables: Vec<(Vec<u8>, Option<Vec<u8>>)>, launch: &mut Launch) -> io::Result<(Process, StdioPipes)> {
        let mut files = Vec::new();
        let mut pipes = StdioPipes { stdin: None, stdout: None, stderr: None };
        // Before V47 `NP_Error` does not work, so the child entry stub sets `pr_CES` itself.
        let set_error = sys::dos_version() < 47;
        let mut error = 0;
        let with_environment = set_error || inherit.is_some() || !variables.is_empty();
        let mut tags = vec![
            0x8000_03fa, 1,       // NP_Cli
            // The program's own stack, or with the entry stub, which runs it
            // on a stack RunCommand makes, the stub's.
            0x8000_03f3, if with_environment { STUB_STACK } else { CHILD_STACK },  // NP_StackSize
            0x8000_03fc, addr(command_name.as_ptr()), // NP_CommandName
            0x8000_03f8, home_dir, // NP_HomeDir
            0x8000_03f9, 0,       // NP_CopyVars
        ];
        if with_environment {
            tags.extend_from_slice(&[0x8000_03eb, (__rust_amiga_child_entry as *const ()).addr() as u32]); // NP_Entry
        } else {
            tags.extend_from_slice(&[
                0x8000_03e9, segment, // NP_Seglist
                0x8000_03ea, u32::from(resident == 0), // NP_FreeSeglist
                0x8000_03fd, addr(arguments.as_ptr()), // NP_Arguments
            ]);
        }
        for (index, (tag, close_tag, stream, input)) in [
            (0x8000_03ec, 0x8000_03ee, self.stdin.as_ref().unwrap_or(default), true),
            (0x8000_03ed, 0x8000_03ef, self.stdout.as_ref().unwrap_or(default), false),
            (0x8000_03f0, 0x8000_03f1, self.stderr.as_ref().unwrap_or(default), false),
        ].into_iter().enumerate() {
            if let Stdio::InheritFile(file) = stream {
                files.push(file.duplicate()?);
            }
            if let Stdio::InheritPipe(pipe) = stream {
                files.push(pipe.duplicate_file()?);
            }
            let handle = if matches!(stream, Stdio::MakePipe) {
                let (reader, writer) = crate::sys::pipe::pipe()?;
                let (child, parent) = if input { (reader, writer) } else { (writer, reader) };
                let handle = child.raw_handle();
                files.push(child.duplicate_file()?);
                *match index {
                    0 => &mut pipes.stdin,
                    1 => &mut pipes.stdout,
                    _ => &mut pipes.stderr,
                } = Some(parent);
                Some(handle)
            } else {
                stream_handle(stream, input, &mut files)?
            };
            if set_error && tag == 0x8000_03f0 {
                error = handle.unwrap_or_else(|| unsafe { sys::error_stream() });
            } else if let Some(handle) = handle {
                if handle == 0 && input {
                    return Err(io::const_error!(io::ErrorKind::InvalidInput, "child stdin is unavailable"));
                }
                tags.extend_from_slice(&[tag, handle, close_tag, 0]);
            } else if input {
                let handle = unsafe { sys::input() };
                if handle != 0 {
                    tags.extend_from_slice(&[tag, handle, close_tag, 0]);
                }
            } else if tag == 0x8000_03ed {
                let handle = unsafe { sys::output() };
                if handle != 0 {
                    tags.extend_from_slice(&[tag, handle, close_tag, 0]);
                }
            } else if tag == 0x8000_03f0 && sys::dos_version() >= 47 {
                let handle = unsafe { sys::error_output() };
                if handle != 0 {
                    tags.extend_from_slice(&[tag, handle, close_tag, 0]);
                }
            }
        }
        if let Some(dir) = &self.cwd {
            let name = to_native(dir)?;
            let lock = held::acquired(unsafe { sys::lock(addr(name.as_ptr()), SHARED_LOCK) })?;
            // SAFETY: the launch is boxed, so the node stays where it is.
            unsafe { launch.directory.list(lock, held::unlock) };
            tags.extend_from_slice(&[0x8000_03f2, lock]); // NP_CurrentDir
        }
        let state = Box::into_raw(Box::new(ChildState {
            status: AtomicI32::new(0),
            finished: AtomicU32::new(0),
            launch_ready: AtomicU32::new(0),
            launch_error: AtomicU32::new(0),
            references: AtomicU32::new(2),
            error,
            resident,
            loaded_segment: if with_environment && resident == 0 { segment } else { 0 },
            launch: with_environment.then(|| EnvLaunch {
                segment,
                arguments: arguments.to_vec(),
                command_name: command_name.to_vec(),
                inherit,
                variables,
            }),
            files,
        }));
        tags.extend_from_slice(&[
            0x8000_0400, (__rust_amiga_child_exit as *const ()).addr() as u32,
            0x8000_0401, state.addr() as u32,
            0, 0,
        ]);
        ACTIVE_CHILDREN.fetch_add(1, Ordering::AcqRel);
        // SAFETY: the OS copies tags and arguments, and the callback owns one state reference.
        let task = unsafe { sys::create_new_proc(addr(tags.as_ptr())) };
        if task == 0 {
            ACTIVE_CHILDREN.fetch_sub(1, Ordering::AcqRel);
            // CreateNewProc owns explicit NP_HomeDir and NP_CurrentDir only
            // on success: the launch's drop gives back what it holds.
            unsafe { drop(Box::from_raw(state)) };
            return Err(io::Error::new(io::ErrorKind::OutOfMemory, "cannot create DOS child process"));
        }
        launch.hand_over();
        let mut process = Process { task, state };
        if with_environment {
            while unsafe { (*state).launch_ready.load(Ordering::Acquire) } == 0 {
                unsafe { futex_wait(&(*state).launch_ready, 0, None) };
            }
            if unsafe { (*state).launch_ready.load(Ordering::Acquire) } != 1 {
                let code = unsafe { (*state).launch_error.load(Ordering::Relaxed) };
                process.wait()?;
                return Err(if code != 0 {
                    io::Error::from_raw_os_error(code as i32)
                } else {
                    io::const_error!(io::ErrorKind::Other, "child exited before environment setup")
                });
            }
        }
        Ok((process, pipes))
    }
}

/// What a launch holds until CreateNewProc gives it to the child: the
/// program's segments or its resident entry's use, the program's home
/// directory and the child's current directory. Dropping it gives back what
/// the child did not take, as the program's end does if it comes first.
#[cfg(target_os = "amigaos")]
struct Launch {
    program: Held,
    home: Held,
    directory: Held,
}

#[cfg(target_os = "amigaos")]
impl Launch {
    /// The child owns all of it now.
    fn hand_over(&mut self) {
        self.program.take();
        self.home.take();
        self.directory.take();
    }
}

#[cfg(target_os = "amigaos")]
impl Drop for Launch {
    fn drop(&mut self) {
        self.directory.release();
        self.home.release();
        self.program.release();
    }
}

#[cfg(target_os = "amigaos")]
fn find_resident(program: &[u8]) -> Option<(u32, u32)> {
    // FindSegment and seg_UC changes must share one Forbid interval.
    unsafe {
        sys::forbid();
        let mut entry = sys::find_segment(addr(program.as_ptr()), 0, 0);
        if entry == 0 {
            entry = sys::find_segment(addr(program.as_ptr()), 0, 1);
        }
        let found = if entry != 0 {
            let fields = crate::ptr::with_exposed_provenance_mut::<u32>(entry as usize);
            let uses = fields.add(1).read() as i32;
            let segment = fields.add(2).read();
            if segment != 0 && (uses == -2 || (0..i32::MAX).contains(&uses)) {
                if uses >= 0 { fields.add(1).write((uses + 1) as u32); }
                Some((segment, entry))
            } else { None }
        } else { None };
        sys::permit();
        found
    }
}

#[cfg(target_os = "amigaos")]
unsafe fn release_resident(entry: u32) {
    // SAFETY: caller owns a FindSegment reference; internal commands have fixed negative count.
    unsafe {
        sys::forbid();
        let uses = crate::ptr::with_exposed_provenance_mut::<u32>(entry as usize + 4);
        if uses.read() as i32 > 0 { uses.write(uses.read() - 1); }
        sys::permit();
    }
}

#[cfg(target_os = "amigaos")]
fn load_program(program: &[u8]) -> io::Result<(u32, u32)> {
    // SAFETY: LoadSeg reads this terminated name and owns the returned segment.
    let segment = crate::sys::env::without_requesters(|| unsafe { sys::load_seg(addr(program.as_ptr())) });
    if segment == 0 {
        return Err(io::Error::last_os_error());
    }
    // PROGDIR: belongs to the executable's drawer, not the parent's.
    let file_lock = unsafe { sys::lock(addr(program.as_ptr()), SHARED_LOCK) };
    if file_lock == 0 {
        let error = io::Error::last_os_error();
        unsafe { sys::unload_seg(segment) };
        return Err(error);
    }
    let home_dir = unsafe { sys::parent_dir(file_lock) };
    let home_error = (home_dir == 0).then(io::Error::last_os_error);
    unsafe { sys::unlock(file_lock) };
    if let Some(error) = home_error {
        unsafe { sys::unload_seg(segment) };
        return Err(error);
    }
    Ok((segment, home_dir))
}

#[cfg(target_os = "amigaos")]
fn search_command_path(program: &[u8]) -> io::Result<(u32, u32)> {
    // cli_CommandDir is the third longword; each BPTR node holds next and lock.
    let mut cli = unsafe { sys::cli() };
    if cli == 0 {
        // Rust worker processes have no CLI, but share the main process's path.
        const PR_CLI: usize = 172;
        let main = crate::sys::thread::main_task();
        if main != 0 {
            let bptr = unsafe { crate::ptr::with_exposed_provenance::<u32>(main as usize + PR_CLI).read() };
            cli = bptr << 2;
        }
    }
    if cli != 0 {
        let mut path = unsafe { crate::ptr::with_exposed_provenance::<u32>(cli as usize + 8).read() };
        while path != 0 {
            let node = crate::ptr::with_exposed_provenance::<u32>((path as usize) << 2);
            let next = unsafe { node.read() };
            let directory = unsafe { node.add(1).read() };
            // SAFETY: spawning needs a DOS process; the path list keeps its
            // directory locked, and the lock is not this call's to unlock.
            let loaded = unsafe { crate::sys::pal::with_current_dir(directory, false, || load_program(program)) };
            match loaded {
                Ok(loaded) => return Ok(loaded),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(error),
            }
            path = next;
        }
    }
    let mut c_program = b"C:".to_vec();
    c_program.extend_from_slice(&program[..program.len() - 1]);
    c_program.push(0);
    load_program(&c_program)
}

#[cfg(target_os = "amigaos")]
fn search_command_override(
    program: &OsStr,
    paths: &OsStr,
    cwd: Option<&OsStr>,
) -> io::Result<(u32, u32)> {
    for directory in env::split_paths(paths) {
        let directory = match cwd {
            Some(cwd) if directory.is_relative() => Path::new(cwd).join(directory),
            _ => directory,
        };
        let candidate = to_native(directory.join(program).as_os_str())?;
        match load_program(&candidate) {
            Ok(loaded) => return Ok(loaded),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(not(target_os = "amigaos"))]
pub fn output(_cmd: &mut Command) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    unsupported()
}

#[cfg(target_os = "amigaos")]
static NEXT_CAPTURE: AtomicU32 = AtomicU32::new(0);

#[cfg(target_os = "amigaos")]
struct OutputCapture {
    directory: PathBuf,
    stdout: PathBuf,
    stderr: PathBuf,
}

#[cfg(target_os = "amigaos")]
impl OutputCapture {
    fn new() -> io::Result<Self> {
        let base = env::temp_dir();
        for _ in 0..32 {
            // 27 characters: a 30-character directory name fails on the Kickstart 2.04 RAM disk.
            let name = format!("novus-out-{:08x}-{:08x}", getpid(), NEXT_CAPTURE.fetch_add(1, Ordering::Relaxed));
            let directory = base.join(name);
            match fs::create_dir(&directory) {
                Ok(()) => return Ok(Self {
                    stdout: directory.join("stdout"),
                    stderr: directory.join("stderr"),
                    directory,
                }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error),
            }
        }
        Err(io::const_error!(io::ErrorKind::AlreadyExists, "cannot allocate output capture directory"))
    }

    fn file(&self, stdout: bool) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.write(true);
        options.create(true);
        options.truncate(true);
        File::open(if stdout { &self.stdout } else { &self.stderr }, &options)
    }
}

#[cfg(target_os = "amigaos")]
impl Drop for OutputCapture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.stdout);
        let _ = fs::remove_file(&self.stderr);
        let _ = fs::remove_dir(&self.directory);
    }
}

#[cfg(target_os = "amigaos")]
pub fn output(cmd: &mut Command) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let capture_stdout = cmd.stdout.as_ref().is_none_or(|stream| matches!(stream, Stdio::MakePipe));
    let capture_stderr = cmd.stderr.as_ref().is_none_or(|stream| matches!(stream, Stdio::MakePipe));
    let capture = if capture_stdout || capture_stderr { Some(OutputCapture::new()?) } else { None };
    let stdout = if capture_stdout { Some(capture.as_ref().unwrap().file(true)?) } else { None };
    let stderr = if capture_stderr { Some(capture.as_ref().unwrap().file(false)?) } else { None };
    let old_stdin = cmd.stdin.as_ref().is_none_or(|stream| matches!(stream, Stdio::MakePipe))
        .then(|| cmd.stdin.replace(Stdio::Null));
    let old_stdout = stdout.map(|file| cmd.stdout.replace(Stdio::InheritFile(file)));
    let old_stderr = stderr.map(|file| cmd.stderr.replace(Stdio::InheritFile(file)));
    let result = cmd.spawn(Stdio::Null, false).and_then(|(mut process, _)| process.wait());
    if let Some(previous) = old_stdin { drop(mem::replace(&mut cmd.stdin, previous)); }
    if let Some(previous) = old_stdout { drop(mem::replace(&mut cmd.stdout, previous)); }
    if let Some(previous) = old_stderr { drop(mem::replace(&mut cmd.stderr, previous)); }
    let status = result?;
    let out = if capture_stdout { fs::read(&capture.as_ref().unwrap().stdout)? } else { Vec::new() };
    let err = if capture_stderr { fs::read(&capture.as_ref().unwrap().stderr)? } else { Vec::new() };
    Ok((status, out, err))
}

#[cfg(target_os = "amigaos")]
fn append_shell_arg(command: &mut Vec<u8>, arg: &OsStr) -> io::Result<()> {
    let native = to_native(arg)?;
    let bytes = &native[..native.len() - 1];
    if bytes.iter().any(|byte| *byte < 0x20 || *byte == 0x7f) {
        return Err(io::const_error!(io::ErrorKind::InvalidInput, "AmigaDOS command argument contains a control character"));
    }
    if !bytes.is_empty() && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || b"-_.:/".contains(byte)) {
        command.extend_from_slice(bytes);
    } else {
        command.push(b'"');
        for &byte in bytes {
            if matches!(byte, b'*' | b'"' | b'$') {
                command.push(b'*');
            }
            command.push(byte);
        }
        command.push(b'"');
    }
    Ok(())
}

#[cfg(target_os = "amigaos")]
fn stream_handle(stream: &Stdio, input: bool, owned: &mut Vec<File>) -> io::Result<Option<u32>> {
    match stream {
        Stdio::Inherit => Ok(None),
        Stdio::Null => {
            let mut options = OpenOptions::new();
            if input {
                options.read(true);
            } else {
                options.write(true);
                options.create(true);
                options.truncate(true);
            }
            let file = File::open(Path::new("NIL:"), &options)?;
            let handle = file.raw_handle();
            owned.push(file);
            Ok(Some(handle))
        }
        Stdio::ParentStdout => Ok(Some(unsafe { sys::output() })),
        Stdio::ParentStderr => Ok(Some(unsafe {
            sys::error_stream()
        })),
        Stdio::InheritFile(file) => Ok(Some(file.raw_handle())),
        Stdio::InheritPipe(pipe) => Ok(Some(pipe.raw_handle())),
        Stdio::MakePipe => unsupported(),
    }
}

#[cfg(target_os = "amigaos")]
pub fn status(cmd: &mut Command) -> io::Result<ExitStatus> {
    let (mut process, _) = cmd.spawn(Stdio::Inherit, true)?;
    process.wait()
}

impl From<ChildPipe> for Stdio {
    fn from(pipe: ChildPipe) -> Stdio {
        #[cfg(target_os = "amigaos")]
        { Stdio::InheritPipe(pipe) }
        #[cfg(not(target_os = "amigaos"))]
        { pipe.diverge() }
    }
}

impl From<io::Stdout> for Stdio {
    fn from(_: io::Stdout) -> Stdio {
        Stdio::ParentStdout
    }
}

impl From<io::Stderr> for Stdio {
    fn from(_: io::Stderr) -> Stdio {
        Stdio::ParentStderr
    }
}

impl From<File> for Stdio {
    fn from(file: File) -> Stdio {
        Stdio::InheritFile(file)
    }
}

impl fmt::Debug for Command {
    // show all attributes
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            let mut debug_command = f.debug_struct("Command");
            debug_command.field("program", &self.program).field("args", &self.args);
            if !self.env.is_unchanged() {
                debug_command.field("env", &self.env);
            }

            if self.cwd.is_some() {
                debug_command.field("cwd", &self.cwd);
            }

            if self.stdin.is_some() {
                debug_command.field("stdin", &self.stdin);
            }
            if self.stdout.is_some() {
                debug_command.field("stdout", &self.stdout);
            }
            if self.stderr.is_some() {
                debug_command.field("stderr", &self.stderr);
            }

            debug_command.finish()
        } else {
            if let Some(ref cwd) = self.cwd {
                write!(f, "cd {cwd:?} && ")?;
            }
            if self.env.does_clear() {
                write!(f, "env -i ")?;
                // Altered env vars will be printed next, that should exactly work as expected.
            } else {
                // Removed env vars need the command to be wrapped in `env`.
                let mut any_removed = false;
                for (key, value_opt) in self.get_envs() {
                    if value_opt.is_none() {
                        if !any_removed {
                            write!(f, "env ")?;
                            any_removed = true;
                        }
                        write!(f, "-u {} ", key.to_string_lossy())?;
                    }
                }
            }
            // Altered env vars can just be added in front of the program.
            for (key, value_opt) in self.get_envs() {
                if let Some(value) = value_opt {
                    write!(f, "{}={value:?} ", key.to_string_lossy())?;
                }
            }
            if self.program != self.args[0] {
                write!(f, "[{:?}] ", self.program)?;
            }
            write!(f, "{:?}", self.args[0])?;

            for arg in &self.args[1..] {
                write!(f, " {:?}", arg)?;
            }
            Ok(())
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
pub struct ExitStatus(i32);

impl ExitStatus {
    pub fn exit_ok(&self) -> Result<(), ExitStatusError> {
        match NonZero::new(self.0) {
            Some(code) => Err(ExitStatusError(code)),
            None => Ok(()),
        }
    }

    pub fn code(&self) -> Option<i32> {
        Some(self.0)
    }
}

impl fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExitStatusError(NonZero<i32>);

impl Into<ExitStatus> for ExitStatusError {
    fn into(self) -> ExitStatus {
        ExitStatus(self.0.get())
    }
}

impl ExitStatusError {
    pub fn code(self) -> Option<NonZero<i32>> {
        Some(self.0)
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub struct ExitCode(u8);

impl ExitCode {
    pub const SUCCESS: ExitCode = ExitCode(0);
    // AmigaDOS scripts ignore return codes below their FailAt level, normally 10.
    pub const FAILURE: ExitCode = ExitCode(if cfg!(target_os = "amigaos") { 20 } else { 1 });

    pub fn as_i32(&self) -> i32 {
        self.0 as i32
    }
}

impl From<u8> for ExitCode {
    fn from(code: u8) -> Self {
        Self(code)
    }
}

#[cfg(not(target_os = "amigaos"))]
pub struct Process(!);

#[cfg(not(target_os = "amigaos"))]
impl Process {
    pub fn id(&self) -> u32 { self.0 }
    pub fn kill(&mut self) -> io::Result<()> { self.0 }
    pub fn wait(&mut self) -> io::Result<ExitStatus> { self.0 }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> { self.0 }
}

#[cfg(target_os = "amigaos")]
struct EnvLaunch {
    segment: u32,
    arguments: Vec<u8>,
    command_name: Vec<u8>,
    // For `env::give_variables`, before `variables`.
    inherit: Option<usize>,
    // `None` deletes the child's local variable.
    variables: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

#[cfg(target_os = "amigaos")]
struct ChildState {
    status: AtomicI32,
    finished: AtomicU32,
    launch_ready: AtomicU32,
    launch_error: AtomicU32,
    references: AtomicU32,
    // Error stream for the child's `pr_CES`, or 0 to leave it alone.
    error: u32,
    resident: u32,
    loaded_segment: u32,
    launch: Option<EnvLaunch>,
    // Only the exit callback touches these after CreateNewProc succeeds.
    files: Vec<File>,
}

#[cfg(target_os = "amigaos")]
const SIGBREAKF_CTRL_C: u32 = 1 << 12;
/// The stack a child program runs on.
#[cfg(target_os = "amigaos")]
const CHILD_STACK: u32 = 65_536;
/// The stack of the process that runs the entry stub: the stub, SetVar,
/// FindVar, RunCommand until it changes stacks, a failed launch's message
/// and the exit callback. They used at most 532 bytes on AmigaOS 3.2,
/// measured with a filled stack across the command, spawn, env, process
/// and memory checks; the rest is margin.
#[cfg(target_os = "amigaos")]
const STUB_STACK: u32 = 4_096;
#[cfg(target_os = "amigaos")]
static ACTIVE_CHILDREN: AtomicU32 = AtomicU32::new(0);
#[cfg(target_os = "amigaos")]
static CHILD_SHUTDOWN_HOOK: AtomicU32 = AtomicU32::new(0);

#[cfg(all(target_os = "amigaos", not(test)))]
crate::arch::global_asm!(
    ".globl __rust_amiga_child_exit\n__rust_amiga_child_exit:\nmove.l %d1,-(%sp)\nmove.l %d0,-(%sp)\njsr __rust_amiga_child_exit_done\nadda.l #8,%sp\nrts"
);
#[cfg(all(target_os = "amigaos", test))]
crate::arch::global_asm!(
    ".globl __rust_amiga_child_exit_test\n__rust_amiga_child_exit_test:\nmove.l %d1,-(%sp)\nmove.l %d0,-(%sp)\njsr __rust_amiga_child_exit_done_test\nadda.l #8,%sp\nrts"
);

#[cfg(target_os = "amigaos")]
unsafe extern "C" {
    #[cfg_attr(test, link_name = "__rust_amiga_child_exit_test")]
    fn __rust_amiga_child_exit();
}

#[cfg(target_os = "amigaos")]
fn fail_child_launch(state: &ChildState, operation: &str) -> i32 {
    let code = unsafe { sys::io_err() };
    crate::eprintln!("*** Cannot {operation} (DOS error {code})");
    state.launch_error.store(code, Ordering::Relaxed);
    state.launch_ready.store(2, Ordering::Release);
    futex_wake_all(&state.launch_ready);
    RETURN_FAIL
}

#[cfg(target_os = "amigaos")]
extern "C" fn __rust_amiga_child_entry() -> i32 {
    // Process.pr_ExitData is at byte 200 on the 32-bit AmigaOS ABI.
    let task = unsafe { sys::find_task(0) } as usize;
    let data = unsafe { crate::ptr::with_exposed_provenance::<u32>(task + 200).read() };
    if data == 0 {
        crate::eprintln!("*** Child launch state is unavailable");
        return RETURN_FAIL;
    }
    let state = unsafe { crate::ptr::with_exposed_provenance::<ChildState>(data as usize).as_ref() };
    let Some(state) = state else {
        crate::eprintln!("*** Child environment launch state is unavailable");
        return RETURN_FAIL;
    };
    let Some(launch) = state.launch.as_ref() else {
        state.launch_ready.store(2, Ordering::Release);
        futex_wake_all(&state.launch_ready);
        return RETURN_FAIL;
    };
    if state.error != 0 {
        unsafe { crate::ptr::with_exposed_provenance_mut::<u32>(task + sys::PROCESS_CES).write(state.error) };
    }
    // SAFETY: the parent waits for `launch_ready`.
    if launch.inherit.is_some_and(|main| !unsafe { crate::sys::env::give_variables(main) }) {
        return fail_child_launch(state, "set child environment variable");
    }
    for (name, value) in &launch.variables {
        let Some(value) = value else {
            // Absent already is as good as deleted.
            unsafe { sys::delete_var(addr(name.as_ptr()), 0x200) };
            continue;
        };
        if unsafe { sys::set_var(addr(name.as_ptr()), addr(value.as_ptr()), (value.len() - 1) as u32, 0x200) } == 0 {
            return fail_child_launch(state, "set child environment variable");
        }
    }
    if unsafe { sys::set_program_name(addr(launch.command_name.as_ptr())) } == 0 {
        return fail_child_launch(state, "set child program name");
    }
    state.launch_ready.store(1, Ordering::Release);
    futex_wake_all(&state.launch_ready);
    let result = unsafe {
        sys::run_command(
            launch.segment,
            CHILD_STACK,
            addr(launch.arguments.as_ptr()),
            (launch.arguments.len() - 1) as u32,
        ) as i32
    };
    if result == -1 {
        crate::eprintln!("*** Cannot run child program (DOS error {})", unsafe { sys::io_err() });
        RETURN_FAIL
    } else {
        result
    }
}

#[cfg(target_os = "amigaos")]
unsafe fn release_child(state: *mut ChildState) {
    // SAFETY: caller owns either the Child handle or callback reference.
    unsafe {
        if (*state).references.fetch_sub(1, Ordering::AcqRel) == 1 {
            drop(Box::from_raw(state));
        }
    }
}

#[cfg(target_os = "amigaos")]
#[cfg_attr(not(test), unsafe(no_mangle))]
#[cfg_attr(test, unsafe(export_name = "__rust_amiga_child_exit_done_test"))]
extern "C" fn __rust_amiga_child_exit_done(code: i32, data: u32) -> i32 {
    // SAFETY: NP_ExitData is the live child-owned reference until this callback.
    unsafe {
        let state = crate::ptr::with_exposed_provenance_mut::<ChildState>(data as usize);
        if (*state).error != 0 {
            // The handle belongs to the parent; do not leave it for DOS to find.
            let task = sys::find_task(0) as usize;
            crate::ptr::with_exposed_provenance_mut::<u32>(task + sys::PROCESS_CES).write(0);
        }
        drop(crate::mem::take(&mut (*state).files));
        if (*state).loaded_segment != 0 {
            sys::unload_seg((*state).loaded_segment);
        }
        if (*state).launch_ready.compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            futex_wake_all(&(*state).launch_ready);
        }
        // DOS cannot unload the parent's callback while this child still runs.
        sys::forbid();
        if (*state).resident != 0 {
            let uses = crate::ptr::with_exposed_provenance_mut::<u32>((*state).resident as usize + 4);
            if uses.read() as i32 > 0 { uses.write(uses.read() - 1); }
        }
        (*state).status.store(code, Ordering::Relaxed);
        (*state).finished.store(1, Ordering::Release);
        futex_wake_all(&(*state).finished);
        ACTIVE_CHILDREN.fetch_sub(1, Ordering::Release);
        release_child(state);
    }
    code
}

#[cfg(target_os = "amigaos")]
fn wait_for_children_at_exit() {
    let mut ticks = 0;
    while ACTIVE_CHILDREN.load(Ordering::Acquire) != 0 {
        // The child may still execute code from this program's callback segment.
        unsafe { sys::delay(2) };
        ticks += 2;
        if ticks == 100 {
            crate::eprintln!("*** Waiting for child processes to exit before unloading program");
        }
    }
}

#[cfg(target_os = "amigaos")]
fn ensure_child_shutdown_hook() -> io::Result<()> {
    // SAFETY: Forbid serializes first registration across DOS processes sharing this program.
    unsafe {
        sys::forbid();
        let registered = CHILD_SHUTDOWN_HOOK.load(Ordering::Relaxed) != 0
            || crate::sys::pal::add_exit_callback(wait_for_children_at_exit);
        if registered {
            CHILD_SHUTDOWN_HOOK.store(1, Ordering::Relaxed);
        }
        sys::permit();
        if registered { Ok(()) } else {
            Err(io::const_error!(io::ErrorKind::OutOfMemory, "cannot register child shutdown"))
        }
    }
}

#[cfg(target_os = "amigaos")]
pub struct Process {
    task: u32,
    state: *mut ChildState,
}

#[cfg(target_os = "amigaos")]
unsafe impl Send for Process {}
#[cfg(target_os = "amigaos")]
unsafe impl Sync for Process {}

#[cfg(target_os = "amigaos")]
impl Process {
    pub fn id(&self) -> u32 { self.task }

    pub fn kill(&mut self) -> io::Result<()> {
        // AmigaOS cannot force a task to exit. Ctrl-C is its request to stop,
        // which a child may honor late or never.
        // SAFETY: the exit callback sets `finished` under a Forbid it never
        // releases, so an unfinished child seen under Forbid is still a task.
        unsafe {
            sys::forbid();
            if (*self.state).finished.load(Ordering::Acquire) == 0 {
                sys::signal(self.task, SIGBREAKF_CTRL_C);
            }
            sys::permit();
        }
        Ok(())
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        // SAFETY: this handle owns a reference until Drop.
        unsafe {
            while (*self.state).finished.load(Ordering::Acquire) == 0 {
                futex_wait(&(*self.state).finished, 0, None);
            }
            Ok(ExitStatus((*self.state).status.load(Ordering::Relaxed)))
        }
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: this handle owns a reference until Drop.
        unsafe {
            Ok(((*self.state).finished.load(Ordering::Acquire) != 0)
                .then(|| ExitStatus((*self.state).status.load(Ordering::Relaxed))))
        }
    }
}

#[cfg(target_os = "amigaos")]
impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: this handle owns one state reference.
        unsafe { release_child(self.state) };
    }
}

pub struct CommandArgs<'a> {
    iter: crate::slice::Iter<'a, OsString>,
}

impl<'a> Iterator for CommandArgs<'a> {
    type Item = &'a OsStr;
    fn next(&mut self) -> Option<&'a OsStr> {
        self.iter.next().map(|os| &**os)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl<'a> ExactSizeIterator for CommandArgs<'a> {
    fn len(&self) -> usize {
        self.iter.len()
    }
    fn is_empty(&self) -> bool {
        self.iter.is_empty()
    }
}

impl<'a> fmt::Debug for CommandArgs<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter.clone()).finish()
    }
}

pub type ChildPipe = crate::sys::pipe::Pipe;

pub fn read_output(
    out: ChildPipe,
    stdout: &mut Vec<u8>,
    err: ChildPipe,
    stderr: &mut Vec<u8>,
) -> io::Result<()> {
    #[cfg(target_os = "amigaos")]
    {
        return crate::thread::scope(|scope| {
            let stderr_task = scope.spawn(|| err.read_to_end(stderr));
            let stdout_result = out.read_to_end(stdout);
            let stderr_result = stderr_task.join().map_err(|_| io::ErrorKind::Other)?;
            stdout_result?;
            stderr_result?;
            Ok(())
        });
    }
    #[cfg(not(target_os = "amigaos"))]
    { match out.diverge() {} }
}

pub fn getpid() -> u32 {
    #[cfg(target_os = "amigaos")]
    return crate::sys::thread::main_task();

    #[cfg(not(target_os = "amigaos"))]
    panic!("no pids on this platform")
}
