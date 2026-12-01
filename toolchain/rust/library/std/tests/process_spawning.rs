#![cfg(not(target_env = "sgx"))]

use std::{env, fs, process, str};

mod common;

#[test]
// Process spawning not supported by Miri, Emscripten and wasi
#[cfg_attr(any(skip_unsupported_miri_tests, target_os = "emscripten", target_os = "wasi"), ignore)]
#[cfg_attr(
    any(target_os = "tvos", target_os = "watchos", target_os = "l4re"),
    ignore = "fork is prohibited"
)]
fn issue_15149() {
    #[cfg(target_os = "amigaos")]
    if env::var_os("NOVUS_PROCESS_SPAWNING_CHILD").is_some() {
        return;
    }

    // If we're the parent, copy our own binary to a new directory.
    let my_path = env::current_exe().unwrap();

    let temp = common::tmpdir();
    let child_dir = temp.join("issue-15140-child");
    fs::create_dir_all(&child_dir).unwrap();

    let child_path = child_dir.join(&format!("mytest{}", env::consts::EXE_SUFFIX));
    fs::copy(&my_path, &child_path).unwrap();

    // Add the new directory to the command search path.
    #[cfg(target_os = "amigaos")]
    let path = env::join_paths([
        std::path::Path::new("RAM:novus-missing-path"),
        std::path::Path::new("issue-15140-child"),
    ])
    .unwrap();
    #[cfg(not(target_os = "amigaos"))]
    let path = {
        let mut paths: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap()).collect();
        paths.push(child_dir.to_path_buf());
        env::join_paths(paths).unwrap()
    };

    // If a custom `runner` is set up for the current target, we'll be executing `./runner ./test`,
    // not just `./test`. For such a case, use the same arguments for child to avoid executing
    // `runner` without an actual executable.
    let args = env::args();
    let mut child = process::Command::new("mytest");
    child.args(args).env("PATH", &path).arg("child");
    #[cfg(target_os = "amigaos")]
    child.current_dir(temp.path()).env("NOVUS_PROCESS_SPAWNING_CHILD", "1");
    let child_output = child.output().unwrap();

    assert!(
        child_output.status.success(),
        "child assertion failed\n child stdout:\n {}\n child stderr:\n {}",
        str::from_utf8(&child_output.stdout).unwrap(),
        str::from_utf8(&child_output.stderr).unwrap()
    );

    #[cfg(target_os = "amigaos")]
    {
        let previous = env::var_os("PATH");
        unsafe { env::set_var("PATH", &path) };
        let inherited = process::Command::new("mytest")
            .args(env::args())
            .arg("child")
            .current_dir(temp.path())
            .env("NOVUS_PROCESS_SPAWNING_CHILD", "1")
            .output();
        unsafe {
            if let Some(previous) = previous {
                env::set_var("PATH", previous);
            } else {
                env::remove_var("PATH");
            }
        }
        assert!(inherited.unwrap().status.success());
    }
}
